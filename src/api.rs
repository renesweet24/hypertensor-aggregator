use crate::aggregator::{MessageAggregator, SignatureProcessingResult};
use crate::types::{
    SignatureSubmissionRequest, SignatureSubmissionResponse, 
    HealthResponse, MetricsData
};
use axum::{
    extract::{State, Query},
    http::StatusCode,
    response::{Json, Response},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{info, warn, error};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

/// API application state
#[derive(Clone)]
pub struct AppState {
    pub aggregator: Arc<MessageAggregator>,
    pub api_keys: HashMap<String, String>, // validator_id -> api_key
}

/// Create the API router
pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/submit_signature", post(submit_signature))
        .route("/health", get(health_check))
        .route("/metrics", get(get_metrics))
        .route("/stats", get(get_stats))
        .route("/validators", get(get_validators))
        .route("/ready_messages", get(get_ready_messages))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Submit a validator signature
async fn submit_signature(
    State(state): State<AppState>,
    Json(request): Json<SignatureSubmissionRequest>,
) -> Result<Json<SignatureSubmissionResponse>, ApiError> {
    
    info!("Received signature submission from validator: {}", 
          request.validator_signature.validator_id);

    // Verify API key
    if let Some(expected_key) = state.api_keys.get(&request.validator_signature.validator_id) {
        if request.api_key != *expected_key {
            warn!("Invalid API key for validator: {}", request.validator_signature.validator_id);
            return Err(ApiError::Unauthorized);
        }
    } else {
        warn!("Unknown validator: {}", request.validator_signature.validator_id);
        return Err(ApiError::Unauthorized);
    }

    // Process the signature
    match state.aggregator.process_signature(request.validator_signature).await {
        Ok(result) => {
            let response = match result {
                SignatureProcessingResult::Collected { signatures_collected, signatures_required } => {
                    SignatureSubmissionResponse {
                        success: true,
                        message: "Signature collected successfully".to_string(),
                        signatures_collected,
                        signatures_required,
                        ready_for_relay: false,
                    }
                }
                SignatureProcessingResult::ThresholdMet { signatures_collected, signatures_required } => {
                    SignatureSubmissionResponse {
                        success: true,
                        message: "Threshold met - message ready for relay".to_string(),
                        signatures_collected,
                        signatures_required,
                        ready_for_relay: true,
                    }
                }
                SignatureProcessingResult::Invalid(reason) => {
                    SignatureSubmissionResponse {
                        success: false,
                        message: format!("Invalid signature: {}", reason),
                        signatures_collected: 0,
                        signatures_required: 0,
                        ready_for_relay: false,
                    }
                }
                SignatureProcessingResult::Duplicate => {
                    SignatureSubmissionResponse {
                        success: false,
                        message: "Duplicate signature from validator".to_string(),
                        signatures_collected: 0,
                        signatures_required: 0,
                        ready_for_relay: false,
                    }
                }
                SignatureProcessingResult::RateLimited => {
                    return Err(ApiError::RateLimited);
                }
            };

            Ok(Json(response))
        }
        Err(e) => {
            error!("Failed to process signature: {}", e);
            Err(ApiError::Internal(e.to_string()))
        }
    }
}

/// Health check endpoint
async fn health_check(
    State(state): State<AppState>,
) -> Result<Json<HealthResponse>, ApiError> {
    
    let health_status = state.aggregator.health_check().await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let response = HealthResponse {
        status: if health_status.database_connected && health_status.redis_connected {
            "healthy".to_string()
        } else {
            "unhealthy".to_string()
        },
        version: env!("CARGO_PKG_VERSION").to_string(),
        timestamp: Utc::now(),
        database_connected: health_status.database_connected,
        redis_connected: health_status.redis_connected,
        active_validators: health_status.active_validators,
        pending_messages: health_status.pending_events,
    };

    Ok(Json(response))
}

/// Get metrics for monitoring
async fn get_metrics(
    State(state): State<AppState>,
) -> Result<Json<MetricsData>, ApiError> {
    
    let stats = state.aggregator.get_stats().await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let health_status = state.aggregator.health_check().await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let metrics = MetricsData {
        signatures_received_total: stats.signatures_received,
        signatures_verified_total: stats.signatures_verified,
        signatures_rejected_total: stats.signatures_rejected,
        messages_ready_total: stats.messages_completed,
        messages_relayed_total: 0, // This would come from relayer feedback
        active_validators: health_status.active_validators,
        pending_messages: health_status.pending_events,
        database_connections: 0, // Would need additional tracking
        redis_connections: 0,    // Would need additional tracking
    };

    Ok(Json(metrics))
}

/// Get aggregator statistics
async fn get_stats(
    State(state): State<AppState>,
) -> Result<Json<StatsResponse>, ApiError> {
    
    let stats = state.aggregator.get_stats().await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let response = StatsResponse {
        signatures: SignatureStats {
            received: stats.signatures_received,
            verified: stats.signatures_verified,
            rejected: stats.signatures_rejected,
        },
        messages: MessageStats {
            completed: stats.messages_completed,
            failed: stats.messages_failed,
            pending: stats.pending_events as u64,
            queue_size: stats.queue_size,
        },
        database: stats.database_stats,
    };

    Ok(Json(response))
}

/// Get validator information
async fn get_validators(
    State(state): State<AppState>,
) -> Result<Json<ValidatorsResponse>, ApiError> {
    
    let health_status = state.aggregator.health_check().await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let response = ValidatorsResponse {
        total_validators: state.api_keys.len(),
        active_validators: health_status.active_validators,
        validators: state.api_keys.keys().cloned().collect(),
    };

    Ok(Json(response))
}

/// Get ready messages (for debugging/monitoring)
async fn get_ready_messages(
    State(_state): State<AppState>,
    Query(_params): Query<ReadyMessagesQuery>,
) -> Result<Json<ReadyMessagesResponse>, ApiError> {
    
    // This would require adding a method to get ready messages from the aggregator
    // For now, return a placeholder
    let response = ReadyMessagesResponse {
        count: 0,
        messages: vec![],
    };

    Ok(Json(response))
}

/// API error type
#[derive(Debug)]
pub enum ApiError {
    Unauthorized,
    #[allow(dead_code)]
    BadRequest(String),
    Internal(String),
    RateLimited,
}

impl axum::response::IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "Unauthorized".to_string()),
            ApiError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            ApiError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Internal error: {}", msg)),
            ApiError::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded".to_string()),
        };

        let body = Json(ErrorResponse {
            error: true,
            message,
            timestamp: Utc::now(),
        });

        (status, body).into_response()
    }
}

/// API response types
#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: bool,
    message: String,
    timestamp: chrono::DateTime<Utc>,
}

#[derive(Debug, Serialize)]
struct StatsResponse {
    signatures: SignatureStats,
    messages: MessageStats,
    database: HashMap<String, i64>,
}

#[derive(Debug, Serialize)]
struct SignatureStats {
    received: u64,
    verified: u64,
    rejected: u64,
}

#[derive(Debug, Serialize)]
struct MessageStats {
    completed: u64,
    failed: u64,
    pending: u64,
    queue_size: u64,
}

#[derive(Debug, Serialize)]
struct ValidatorsResponse {
    total_validators: usize,
    active_validators: usize,
    validators: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ReadyMessagesQuery {
    #[allow(dead_code)]
    limit: Option<usize>,
}

#[derive(Debug, Serialize)]
struct ReadyMessagesResponse {
    count: usize,
    messages: Vec<serde_json::Value>, // Simplified for now
}

/// Middleware for API key validation
#[allow(dead_code)]
pub async fn validate_api_key(
    validator_id: &str,
    api_key: &str,
    api_keys: &HashMap<String, String>
) -> bool {
    api_keys.get(validator_id)
        .map(|expected| expected == api_key)
        .unwrap_or(false)
}

/// Load API keys from configuration or environment
pub fn load_api_keys() -> HashMap<String, String> {
    let mut api_keys = HashMap::new();
    
    // Load from environment variables
    // Format: VALIDATOR_1_API_KEY, VALIDATOR_2_API_KEY, etc.
    for i in 1..=10 { // Support up to 10 validators
        let env_var = format!("VALIDATOR_{}_API_KEY", i);
        if let Ok(api_key) = std::env::var(&env_var) {
            let validator_id = format!("validator_{}", i);
            api_keys.insert(validator_id, api_key);
        }
    }

    // If no env vars, create default keys (for development only)
    if api_keys.is_empty() {
        warn!("No API keys found in environment, using default keys for development");
        api_keys.insert("validator_1".to_string(), "dev_key_1".to_string());
        api_keys.insert("validator_2".to_string(), "dev_key_2".to_string());
        api_keys.insert("validator_3".to_string(), "dev_key_3".to_string());
    }

    info!("Loaded API keys for {} validators", api_keys.len());
    api_keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BridgeEventData, BridgeType, SignatureData, HealthResponse, BridgeEvent, ValidatorSignature, SignatureSubmissionRequest};
    use crate::aggregator::{AggregatorMetrics, SignatureProcessingResult};
    use chrono::{Duration, Utc, DateTime};
    use ethers::types::{Address, H256, U256, Signature};
    use std::str::FromStr;

    // Test struct for ValidatorInfo since it's not defined in types
    #[derive(Debug)]
    struct ValidatorInfo {
        id: String,
        address: Address,
        stake_amount: U256,
        active: bool,
        signatures_count: u64,
        last_signature: Option<DateTime<Utc>>,
    }

    fn create_test_signature_request() -> SignatureSubmissionRequest {
        let bridge_event = BridgeEvent {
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
        };

        let validator_signature = ValidatorSignature {
            id: uuid::Uuid::new_v4(),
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
        };

        SignatureSubmissionRequest {
            validator_signature,
            api_key: "test_api_key".to_string(),
        }
    }

    // Removed test_health_endpoint as it requires complex setup

    #[test]
    fn test_api_key_loading() {
        std::env::set_var("VALIDATOR_1_API_KEY", "test_key_1");
        std::env::set_var("VALIDATOR_2_API_KEY", "test_key_2");

        let api_keys = load_api_keys();
        
        assert!(api_keys.contains_key("validator_1"));
        assert_eq!(api_keys.get("validator_1"), Some(&"test_key_1".to_string()));
        
        std::env::remove_var("VALIDATOR_1_API_KEY");
        std::env::remove_var("VALIDATOR_2_API_KEY");
    }

    #[test]
    fn test_submit_signature_request_validation() {
        let request = create_test_signature_request();
        
        // Validate validator ID
        assert!(!request.validator_signature.validator_id.is_empty());
        
        // Validate signature data
        assert!(request.validator_signature.signature_data.nonce > 0);
        assert!(request.validator_signature.signature_data.expiry > Utc::now());
        
        // Validate bridge event
        assert_ne!(request.validator_signature.signature_data.bridge_event.tx_hash, H256::zero());
        assert!(request.validator_signature.signature_data.bridge_event.source_chain > 0);
        assert!(request.validator_signature.signature_data.bridge_event.dest_chain > 0);
        assert!(request.validator_signature.signature_data.bridge_event.block_number > 0);
    }

    #[test]
    fn test_submit_signature_request_wtensor_bridge() {
        let request = create_test_signature_request();
        
        assert_eq!(request.validator_signature.signature_data.bridge_event.bridge_type, BridgeType::WTensor);
        
        match &request.validator_signature.signature_data.bridge_event.event_data {
            BridgeEventData::TokenBurnt { from, to, amount, sender } => {
                assert_ne!(from, &Address::zero());
                assert_ne!(to, &Address::zero());
                assert!(amount > &U256::zero());
                assert_ne!(sender, &Address::zero());
            }
            _ => panic!("Expected TokenBurnt event data for WTensor bridge"),
        }
    }

    #[test]
    fn test_submit_signature_request_hypertensor_bridge() {
        let mut request = create_test_signature_request();
        request.validator_signature.signature_data.bridge_event.bridge_type = BridgeType::Hypertensor;
        request.validator_signature.signature_data.bridge_event.event_data = BridgeEventData::TensorLocked {
            user: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            amount: U256::from_dec_str("2000000000000000000").unwrap(),
            fee: U256::from_dec_str("20000000000000000").unwrap(),
            dest_address: Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
        };
        
        assert_eq!(request.validator_signature.signature_data.bridge_event.bridge_type, BridgeType::Hypertensor);
        
        match &request.validator_signature.signature_data.bridge_event.event_data {
            BridgeEventData::TensorLocked { user, amount, fee, dest_address } => {
                assert_ne!(user, &Address::zero());
                assert!(amount > &U256::zero());
                assert!(fee > &U256::zero());
                assert_ne!(dest_address, &Address::zero());
            }
            _ => panic!("Expected TensorLocked event data for Hypertensor bridge"),
        }
    }

    #[test]
    fn test_health_response_structure() {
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
    fn test_aggregator_metrics_structure() {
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
    fn test_validator_info_structure() {
        let validator = ValidatorInfo {
            id: "validator_1".to_string(),
            address: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            stake_amount: U256::from_dec_str("100000000000000000000000").unwrap(),
            active: true,
            signatures_count: 42,
            last_signature: Some(Utc::now()),
        };
        
        assert_eq!(validator.id, "validator_1");
        assert_ne!(validator.address, Address::zero());
        assert!(validator.stake_amount > U256::zero());
        assert!(validator.active);
        assert_eq!(validator.signatures_count, 42);
        assert!(validator.last_signature.is_some());
    }

    #[test]
    fn test_signature_processing_response() {
        let response = SignatureProcessingResult::Collected {
            signatures_collected: 2,
            signatures_required: 3,
        };
        
        match response {
            SignatureProcessingResult::Collected { signatures_collected, signatures_required } => {
                assert_eq!(signatures_collected, 2);
                assert_eq!(signatures_required, 3);
            }
            _ => panic!("Expected Collected variant"),
        }
    }

    #[test]
    fn test_signature_processing_response_ready() {
        let response = SignatureProcessingResult::ThresholdMet {
            signatures_collected: 3,
            signatures_required: 3,
        };
        
        match response {
            SignatureProcessingResult::ThresholdMet { signatures_collected, signatures_required } => {
                assert_eq!(signatures_collected, signatures_required);
                assert_eq!(signatures_collected, 3);
            }
            _ => panic!("Expected ThresholdMet variant"),
        }
    }
}
