use crate::config::AggregatorConfig;
use crate::database::Database;
use crate::message_queue::MessageQueue;
use crate::signature_verifier::SignatureVerifier;
use crate::types::{
    AggregatorError, ValidatorSignature, BridgeEvent, ReadyBridgeMessage
};
use chrono::{DateTime, Utc, Duration};
use ethers::types::H256;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{RwLock, Mutex};
use tracing::{info, debug};
use uuid::Uuid;

/// Core aggregator service that collects and verifies validator signatures
pub struct MessageAggregator {
    config: AggregatorConfig,
    database: Database,
    message_queue: MessageQueue,
    signature_verifier: Arc<RwLock<SignatureVerifier>>,
    
    // In-memory tracking
    pending_events: Arc<Mutex<HashMap<H256, PendingEvent>>>,
    
    // Metrics
    metrics: Arc<Mutex<AggregatorMetrics>>,
}

/// A pending bridge event collecting signatures
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct PendingEvent {
    bridge_event: BridgeEvent,
    signatures: Vec<ValidatorSignature>,
    created_at: DateTime<Utc>,
    signatures_required: usize,
    message_id: Option<Uuid>,
}

/// Aggregator metrics
#[derive(Debug, Default)]
pub struct AggregatorMetrics {
    pub signatures_received: u64,
    pub signatures_verified: u64,
    pub signatures_rejected: u64,
    pub messages_completed: u64,
    pub messages_failed: u64,
    pub events_processed: u64,
}

impl MessageAggregator {
    /// Create a new message aggregator
    pub async fn new(config: AggregatorConfig) -> Result<Self, AggregatorError> {
        // Initialize database
        let database = Database::new(&config.database).await?;
        
        // Initialize message queue
        let message_queue = MessageQueue::new(&config.redis).await?;
        
        // Get validators from database
        let validators = database.get_active_validators().await?;
        let signature_verifier = Arc::new(RwLock::new(SignatureVerifier::new(validators)));
        
        let aggregator = Self {
            config,
            database,
            message_queue,
            signature_verifier,
            pending_events: Arc::new(Mutex::new(HashMap::new())),
            metrics: Arc::new(Mutex::new(AggregatorMetrics::default())),
        };

        info!("Message aggregator initialized with {} validators", 
              aggregator.config.validators.total_validators);

        Ok(aggregator)
    }

    /// Process a validator signature submission
    pub async fn process_signature(
        &self,
        validator_signature: ValidatorSignature
    ) -> Result<SignatureProcessingResult, AggregatorError> {
        
        // Update metrics
        {
            let mut metrics = self.metrics.lock().await;
            metrics.signatures_received += 1;
        }

        info!("Processing signature from validator: {} for event: {}", 
              validator_signature.validator_id, validator_signature.event_hash);

        // 1. Check rate limiting
        let rate_limit_ok = self.message_queue.check_rate_limit(
            &validator_signature.validator_id,
            self.config.security.rate_limit_per_minute,
            60
        ).await?;

        if !rate_limit_ok {
            return Ok(SignatureProcessingResult::RateLimited);
        }

        // 2. Validate message timing
        {
            let verifier = self.signature_verifier.read().await;
            verifier.validate_message_timing(
                &validator_signature,
                self.config.security.message_expiry_seconds
            )?;
        }

        // 3. Get or create bridge event
        let bridge_event = self.get_or_create_bridge_event(&validator_signature).await?;

        // 4. Verify the signature
        let verification_result = {
            let verifier = self.signature_verifier.read().await;
            verifier.verify_signature(&validator_signature, &bridge_event).await?
        };

        if !verification_result {
            let mut metrics = self.metrics.lock().await;
            metrics.signatures_rejected += 1;
            return Ok(SignatureProcessingResult::Invalid("Signature verification failed".to_string()));
        }

        // Update metrics for successful verification
        {
            let mut metrics = self.metrics.lock().await;
            metrics.signatures_verified += 1;
        }

        // 5. Check for duplicate signature
        if self.has_duplicate_signature(&validator_signature).await? {
            return Ok(SignatureProcessingResult::Duplicate);
        }

        // 6. Store bridge event first (required for foreign key constraint)
        self.database.store_bridge_event(&bridge_event).await?;

        // 7. Store signature in database
        self.database.store_validator_signature(&validator_signature).await?;

        // 8. Create bridge message and check threshold
        let threshold_result = self.add_signature_and_check_threshold(
            &validator_signature,
            &bridge_event
        ).await?;

        match threshold_result {
            ThresholdResult::ThresholdMet(ready_message) => {
                // Publish to relayer queue
                self.message_queue.publish_ready_message(&ready_message).await?;
                
                // Update metrics
                {
                    let mut metrics = self.metrics.lock().await;
                    metrics.messages_completed += 1;
                }

                info!("Threshold met for event: {} - published to relayer queue", 
                      validator_signature.event_hash);

                Ok(SignatureProcessingResult::ThresholdMet {
                    signatures_collected: ready_message.validator_signatures.len(),
                    signatures_required: self.config.validators.required_signatures,
                })
            }
            ThresholdResult::WaitingForMore { collected, required } => {
                debug!("Signature collected: {}/{} for event: {}", 
                       collected, required, validator_signature.event_hash);

                Ok(SignatureProcessingResult::Collected {
                    signatures_collected: collected,
                    signatures_required: required,
                })
            }
        }
    }

    /// Get bridge event from signature data or create if it doesn't exist
    async fn get_or_create_bridge_event(
        &self,
        signature: &ValidatorSignature
    ) -> Result<BridgeEvent, AggregatorError> {
        
        // First try to get from database
        // Since we might not have stored the bridge event yet, we'll reconstruct from signature
        Ok(signature.signature_data.bridge_event.clone())
    }

    /// Check if we already have a signature from this validator for this event
    async fn has_duplicate_signature(
        &self,
        signature: &ValidatorSignature
    ) -> Result<bool, AggregatorError> {
        
        let existing_signatures = self.database
            .get_signatures_for_event(signature.event_hash)
            .await?;

        let duplicate = existing_signatures.iter().any(|sig| {
            sig.validator_address == signature.validator_address
        });

        Ok(duplicate)
    }

    /// Add signature to pending events and check if threshold is met
    async fn add_signature_and_check_threshold(
        &self,
        signature: &ValidatorSignature,
        bridge_event: &BridgeEvent
    ) -> Result<ThresholdResult, AggregatorError> {
        
        // Note: Bridge event is now stored before this function is called
        // to satisfy foreign key constraints

        // Create or get bridge message
        let _message_id = self.database.create_bridge_message(
            signature.event_hash,
            self.config.validators.required_signatures
        ).await?;

        // Check if threshold is met
        if let Some(ready_message) = self.database
            .check_signature_threshold(signature.event_hash)
            .await? {
            
            // Clean up pending events
            {
                let mut pending = self.pending_events.lock().await;
                pending.remove(&signature.event_hash);
            }

            Ok(ThresholdResult::ThresholdMet(ready_message))
        } else {
            // Get current count
            let signatures = self.database
                .get_signatures_for_event(signature.event_hash)
                .await?;

            Ok(ThresholdResult::WaitingForMore {
                collected: signatures.len(),
                required: self.config.validators.required_signatures,
            })
        }
    }


    /// Get current aggregator statistics
    pub async fn get_stats(&self) -> Result<AggregatorStats, AggregatorError> {
        let db_stats = self.database.get_stats().await?;
        let queue_stats = self.message_queue.get_stats().await?;
        let metrics = self.metrics.lock().await.clone();
        
        let pending_count = {
            let pending = self.pending_events.lock().await;
            pending.len()
        };

        Ok(AggregatorStats {
            signatures_received: metrics.signatures_received,
            signatures_verified: metrics.signatures_verified,
            signatures_rejected: metrics.signatures_rejected,
            messages_completed: metrics.messages_completed,
            messages_failed: metrics.messages_failed,
            pending_events: pending_count,
            queue_size: queue_stats.queue_size as u64,
            database_stats: db_stats,
        })
    }

    /// Clean up expired events and signatures
    pub async fn cleanup_expired(&self) -> Result<CleanupResult, AggregatorError> {
        let cleanup_age_hours = 24; // Clean up events older than 24 hours
        
        // Clean up database
        let db_cleaned = self.database.cleanup_old_records(cleanup_age_hours).await?;
        
        // Clean up message queue
        let queue_cleaned = self.message_queue.cleanup_expired_messages().await?;
        
        // Clean up in-memory pending events
        let mut memory_cleaned = 0;
        {
            let mut pending = self.pending_events.lock().await;
            let cutoff = Utc::now() - Duration::hours(cleanup_age_hours as i64);
            
            pending.retain(|_, event| {
                if event.created_at < cutoff {
                    memory_cleaned += 1;
                    false
                } else {
                    true
                }
            });
        }

        let result = CleanupResult {
            database_records_cleaned: db_cleaned,
            queue_messages_cleaned: queue_cleaned,
            memory_events_cleaned: memory_cleaned,
        };

        if result.total_cleaned() > 0 {
            info!("Cleanup completed: {} records cleaned", result.total_cleaned());
        }

        Ok(result)
    }

    /// Health check for all components
    pub async fn health_check(&self) -> Result<HealthStatus, AggregatorError> {
        let database_healthy = self.database.health_check().await.unwrap_or(false);
        let redis_healthy = self.message_queue.health_check().await.unwrap_or(false);
        
        let validators_count = {
            let verifier = self.signature_verifier.read().await;
            verifier.get_authorized_validators().len()
        };

        Ok(HealthStatus {
            database_connected: database_healthy,
            redis_connected: redis_healthy,
            active_validators: validators_count,
            pending_events: {
                let pending = self.pending_events.lock().await;
                pending.len()
            },
        })
    }

    /// Get metrics for monitoring
    pub async fn get_metrics(&self) -> AggregatorMetrics {
        self.metrics.lock().await.clone()
    }
}

/// Result of processing a validator signature
#[derive(Debug)]
pub enum SignatureProcessingResult {
    Collected {
        signatures_collected: usize,
        signatures_required: usize,
    },
    ThresholdMet {
        signatures_collected: usize,
        signatures_required: usize,
    },
    Invalid(String),
    Duplicate,
    RateLimited,
}

/// Result of checking signature threshold
enum ThresholdResult {
    ThresholdMet(ReadyBridgeMessage),
    WaitingForMore {
        collected: usize,
        required: usize,
    },
}

/// Aggregator statistics
#[derive(Debug, Clone)]
pub struct AggregatorStats {
    pub signatures_received: u64,
    pub signatures_verified: u64,
    pub signatures_rejected: u64,
    pub messages_completed: u64,
    pub messages_failed: u64,
    pub pending_events: usize,
    pub queue_size: u64,
    pub database_stats: HashMap<String, i64>,
}

/// Cleanup results
#[derive(Debug)]
pub struct CleanupResult {
    pub database_records_cleaned: u64,
    pub queue_messages_cleaned: u64,
    pub memory_events_cleaned: u64,
}

impl CleanupResult {
    pub fn total_cleaned(&self) -> u64 {
        self.database_records_cleaned + self.queue_messages_cleaned + self.memory_events_cleaned
    }
}

/// Health status
#[derive(Debug)]
pub struct HealthStatus {
    pub database_connected: bool,
    pub redis_connected: bool,
    pub active_validators: usize,
    pub pending_events: usize,
}

impl Clone for AggregatorMetrics {
    fn clone(&self) -> Self {
        Self {
            signatures_received: self.signatures_received,
            signatures_verified: self.signatures_verified,
            signatures_rejected: self.signatures_rejected,
            messages_completed: self.messages_completed,
            messages_failed: self.messages_failed,
            events_processed: self.events_processed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BridgeEventData, BridgeType, SignatureData, HealthResponse};
    use ethers::types::{Address, H256, U256, Signature};
    use std::str::FromStr;
    use uuid::Uuid;
    use chrono::{Duration, DateTime};


    fn create_test_bridge_event() -> BridgeEvent {
        BridgeEvent {
            tx_hash: H256::from_str("0x1234567890123456789012345678901234567890123456789012345678901234").unwrap(),
            source_chain: 1,
            dest_chain: 42,
            bridge_type: BridgeType::WTensor,
            event_data: BridgeEventData::TokenBurnt {
                from: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
                to: Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
                amount: U256::from_dec_str("1000000000000000000").unwrap(),
                sender: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            },
            block_number: 12345,
            timestamp: DateTime::from_timestamp(1640995200, 0).unwrap(), // Fixed timestamp: 2022-01-01 00:00:00 UTC
        }
    }

    fn create_test_validator_signature() -> ValidatorSignature {
        let bridge_event = create_test_bridge_event();
        ValidatorSignature {
            id: Uuid::new_v4(),
            validator_id: "validator_1".to_string(),
            validator_address: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            signature: Signature { r: U256::zero(), s: U256::zero(), v: 27 },
            event_hash: bridge_event.hash(),
            message_hash: H256::from_str("0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890").unwrap(),
            chain_id: 1,
            timestamp: Utc::now(),
            signature_data: SignatureData {
                bridge_event,
                nonce: 1,
                expiry: Utc::now() + Duration::minutes(5),
            },
        }
    }

    #[test]
    fn test_pending_event_creation() {
        let bridge_event = create_test_bridge_event();
        let pending_event = PendingEvent {
            bridge_event: bridge_event.clone(),
            signatures: Vec::new(),
            created_at: Utc::now(),
            signatures_required: 3,
            message_id: Some(Uuid::new_v4()),
        };

        assert_eq!(pending_event.bridge_event.tx_hash, bridge_event.tx_hash);
        assert_eq!(pending_event.signatures.len(), 0);
        assert_eq!(pending_event.signatures_required, 3);
        assert!(pending_event.message_id.is_some());
    }

    #[test]
    fn test_aggregator_metrics_default() {
        let metrics = AggregatorMetrics::default();
        
        assert_eq!(metrics.signatures_received, 0);
        assert_eq!(metrics.signatures_verified, 0);
        assert_eq!(metrics.signatures_rejected, 0);
        assert_eq!(metrics.messages_completed, 0);
        assert_eq!(metrics.messages_failed, 0);
        assert_eq!(metrics.events_processed, 0);
    }

    #[test]
    fn test_signature_processing_result_creation() {
        let result = SignatureProcessingResult::Collected {
            signatures_collected: 2,
            signatures_required: 3,
        };

        match result {
            SignatureProcessingResult::Collected { signatures_collected, signatures_required } => {
                assert_eq!(signatures_collected, 2);
                assert_eq!(signatures_required, 3);
            }
            _ => panic!("Expected Collected variant"),
        }
    }

    #[test]
    fn test_aggregator_metrics_creation() {
        let metrics = AggregatorMetrics {
            signatures_received: 100,
            signatures_verified: 95,
            signatures_rejected: 5,
            messages_completed: 30,
            messages_failed: 2,
            events_processed: 50,
        };

        assert_eq!(metrics.signatures_received, 100);
        assert_eq!(metrics.signatures_verified, 95);
        assert_eq!(metrics.signatures_rejected, 5);
        assert_eq!(metrics.messages_completed, 30);
        assert_eq!(metrics.messages_failed, 2);
        assert_eq!(metrics.events_processed, 50);
    }

    #[test]
    fn test_health_response_creation() {
        let health = HealthResponse {
            status: "healthy".to_string(),
            version: "0.1.0".to_string(),
            timestamp: Utc::now(),
            database_connected: true,
            redis_connected: true,
            active_validators: 3,
            pending_messages: 0,
        };

        assert_eq!(health.status, "healthy");
        assert_eq!(health.version, "0.1.0");
        assert!(health.database_connected);
        assert!(health.redis_connected);
        assert_eq!(health.active_validators, 3);
        assert_eq!(health.pending_messages, 0);
    }

    #[test]
    fn test_bridge_event_hash_consistency() {
        let event1 = create_test_bridge_event();
        let event2 = create_test_bridge_event();
        
        // Same events should have same hash
        assert_eq!(event1.hash(), event2.hash());
    }

    #[test]
    fn test_signature_data_expiry_validation() {
        let signature = create_test_validator_signature();
        
        // Should not be expired
        assert!(signature.signature_data.expiry > Utc::now());
        
        // Create expired signature
        let mut expired_signature = signature.clone();
        expired_signature.signature_data.expiry = Utc::now() - Duration::minutes(1);
        
        assert!(expired_signature.signature_data.expiry < Utc::now());
    }

    #[test]
    fn test_aggregator_metrics_increment_operations() {
        let mut metrics = AggregatorMetrics::default();
        
        // Simulate incrementing metrics
        metrics.signatures_received += 1;
        metrics.signatures_verified += 1;
        metrics.events_processed += 1;
        
        assert_eq!(metrics.signatures_received, 1);
        assert_eq!(metrics.signatures_verified, 1);
        assert_eq!(metrics.events_processed, 1);
        assert_eq!(metrics.signatures_rejected, 0);
    }
}
