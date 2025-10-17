use chrono::{DateTime, Utc};
use ethers::types::{Address, H256, U256, Signature};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Bridge event types for different bridge implementations
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum BridgeType {
    WTensor,
    Hypertensor,
}

/// Bridge event from source chain
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeEvent {
    pub tx_hash: H256,
    pub source_chain: u64,
    pub dest_chain: u64,
    pub bridge_type: BridgeType,
    pub event_data: BridgeEventData,
    pub block_number: u64,
    pub timestamp: DateTime<Utc>,
}

/// Event data variants for different bridge types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum BridgeEventData {
    TokenBurnt {
        from: Address,
        to: Address,
        amount: U256,
        sender: Address,
    },
    TensorLocked {
        user: Address,
        amount: U256,
        fee: U256,
        dest_address: Address,
    },
}

/// Signature submitted by a validator
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatorSignature {
    pub id: Uuid,
    pub validator_id: String,
    pub validator_address: Address,
    pub signature: Signature,
    pub event_hash: H256,
    pub message_hash: H256,
    pub chain_id: u64,
    pub timestamp: DateTime<Utc>,
    pub signature_data: SignatureData,
}

/// Data that was signed by the validator
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignatureData {
    pub bridge_event: BridgeEvent,
    pub nonce: u64,
    pub expiry: DateTime<Utc>,
}

/// Message ready for relaying (3/3 signatures collected)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadyBridgeMessage {
    pub id: Uuid,
    pub event_hash: H256,
    pub bridge_event: BridgeEvent,
    pub validator_signatures: Vec<ValidatorSignature>,
    pub created_at: DateTime<Utc>,
    pub status: MessageStatus,
}

/// Status of a bridge message
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MessageStatus {
    Collecting,      // Still collecting signatures
    ReadyForRelay,   // All signatures collected, ready for relayers
    Relayed,         // Successfully relayed to destination
    Failed,          // Failed to relay
    Expired,         // Message expired before completion
}

/// Validator configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatorConfig {
    pub id: String,
    pub address: Address,
    pub public_key: String,
    pub stake_amount: U256,
    pub active: bool,
}

/// API request to submit a signature
#[derive(Debug, Deserialize)]
pub struct SignatureSubmissionRequest {
    pub validator_signature: ValidatorSignature,
    pub api_key: String,
}

/// API response for signature submission
#[derive(Debug, Serialize)]
pub struct SignatureSubmissionResponse {
    pub success: bool,
    pub message: String,
    pub signatures_collected: usize,
    pub signatures_required: usize,
    pub ready_for_relay: bool,
}

/// Health check response
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub timestamp: DateTime<Utc>,
    pub database_connected: bool,
    pub redis_connected: bool,
    pub active_validators: usize,
    pub pending_messages: usize,
}

/// Metrics data
#[derive(Debug, Serialize)]
pub struct MetricsData {
    pub signatures_received_total: u64,
    pub signatures_verified_total: u64,
    pub signatures_rejected_total: u64,
    pub messages_ready_total: u64,
    pub messages_relayed_total: u64,
    pub active_validators: usize,
    pub pending_messages: usize,
    pub database_connections: usize,
    pub redis_connections: usize,
}

/// Database models
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DbValidatorSignature {
    pub id: Uuid,
    pub event_hash: String,
    pub validator_id: String,
    pub validator_address: String,
    pub signature: String,
    pub message_hash: String,
    pub chain_id: i64,
    pub signature_data: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub verified: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DbBridgeMessage {
    pub id: Uuid,
    pub event_hash: String,
    pub bridge_event: serde_json::Value,
    pub signatures_required: i32,
    pub signatures_collected: i32,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Error types
#[derive(thiserror::Error, Debug)]
pub enum AggregatorError {
    #[error("Database error: {0}")]
    Database(#[from] tokio_postgres::Error),
    
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),
    
    #[error("Deadpool Redis error: {0}")]
    DeadpoolRedis(#[from] deadpool_redis::redis::RedisError),
    
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    
    #[error("Invalid signature: {0}")]
    #[allow(dead_code)]
    InvalidSignature(String),
    
    #[error("Unauthorized validator: {0}")]
    UnauthorizedValidator(Address),
    
    #[error("Signature verification failed: {0}")]
    SignatureVerification(String),
    
    #[error("Message expired: {0}")]
    MessageExpired(H256),
    
    #[error("Duplicate signature from validator: {0}")]
    #[allow(dead_code)]
    DuplicateSignature(String),
    
    #[error("Configuration error: {0}")]
    Configuration(String),
    
    #[error("Internal error: {0}")]
    Internal(String),
    
    #[error("Prometheus error: {0}")]
    Prometheus(#[from] prometheus::Error),
    
    #[error("Hex parsing error: {0}")]
    HexParsing(String),
}

impl BridgeEvent {
    /// Calculate the hash of this bridge event
    pub fn hash(&self) -> H256 {
        use sha3::{Digest, Keccak256};
        
        let serialized = serde_json::to_string(self).unwrap();
        let hash = Keccak256::digest(serialized.as_bytes());
        H256::from_slice(&hash)
    }

    /// Create the message that validators should sign
    pub fn to_signing_message(&self, nonce: u64, expiry: DateTime<Utc>) -> Vec<u8> {
        use ethers::abi::{encode, Token};
        
        match &self.event_data {
            BridgeEventData::TokenBurnt { from: _, to, amount, sender } => {
                encode(&[
                    Token::Address(*to),
                    Token::Uint(U256::from(self.source_chain)),
                    Token::Uint(U256::from(self.dest_chain)),
                    Token::Uint(*amount),
                    Token::FixedBytes(self.tx_hash.as_bytes().to_vec()),
                    Token::Address(*sender),
                    Token::Uint(U256::from(nonce)),
                    Token::Uint(U256::from(expiry.timestamp() as u64)),
                ])
            }
            BridgeEventData::TensorLocked { user, amount, dest_address, .. } => {
                let mut source_chain_bytes = [0u8; 32];
                U256::from(self.source_chain).to_big_endian(&mut source_chain_bytes);
                
                encode(&[
                    Token::Address(*user),
                    Token::Uint(*amount),
                    Token::FixedBytes(source_chain_bytes.to_vec()),
                    Token::Uint(U256::from(self.dest_chain)),
                    Token::FixedBytes(self.tx_hash.as_bytes().to_vec()),
                    Token::Address(*dest_address),
                    Token::Uint(U256::from(nonce)),
                    Token::Uint(U256::from(expiry.timestamp() as u64)),
                ])
            }
        }
    }
}

impl ValidatorSignature {
    /// Verify this signature against the expected message
    #[allow(dead_code)]
    pub fn verify(&self, expected_message_hash: H256, validator_address: Address) -> bool {
        use ethers::utils::hash_message;
        
        // Check if the message hash matches
        if self.message_hash != expected_message_hash {
            return false;
        }
        
        // Verify the signature
        match self.signature.recover(hash_message(expected_message_hash.as_bytes())) {
            Ok(recovered_address) => recovered_address == validator_address,
            Err(_) => false,
        }
    }
}

impl ToString for BridgeType {
    fn to_string(&self) -> String {
        match self {
            BridgeType::WTensor => "WTensor".to_string(),
            BridgeType::Hypertensor => "Hypertensor".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn test_bridge_type_serialization() {
        assert_eq!(serde_json::to_string(&BridgeType::WTensor).unwrap(), "\"WTensor\"");
        assert_eq!(serde_json::to_string(&BridgeType::Hypertensor).unwrap(), "\"Hypertensor\"");
    }

    #[test]
    fn test_bridge_type_deserialization() {
        assert_eq!(serde_json::from_str::<BridgeType>("\"WTensor\"").unwrap(), BridgeType::WTensor);
        assert_eq!(serde_json::from_str::<BridgeType>("\"Hypertensor\"").unwrap(), BridgeType::Hypertensor);
    }

    #[test]
    fn test_bridge_type_to_string() {
        assert_eq!(BridgeType::WTensor.to_string(), "WTensor");
        assert_eq!(BridgeType::Hypertensor.to_string(), "Hypertensor");
    }

    #[test]
    fn test_bridge_event_creation() {
        let event = create_test_bridge_event();
        
        assert_eq!(event.source_chain, 1);
        assert_eq!(event.dest_chain, 42);
        assert_eq!(event.bridge_type, BridgeType::WTensor);
        assert_eq!(event.block_number, 12345);
        assert_ne!(event.tx_hash, H256::zero());
        
        match &event.event_data {
            BridgeEventData::TokenBurnt { from, to, amount, sender } => {
                assert_ne!(*from, Address::zero());
                assert_ne!(*to, Address::zero());
                assert!(*amount > U256::zero());
                assert_ne!(*sender, Address::zero());
            }
            _ => panic!("Expected TokenBurnt event data"),
        }
    }

    #[test]
    fn test_bridge_event_hash_consistency() {
        let event1 = create_test_bridge_event();
        let event2 = create_test_bridge_event();
        
        // Same events should have same hash
        assert_eq!(event1.hash(), event2.hash());
    }

    #[test]
    fn test_bridge_event_hash_uniqueness() {
        let event1 = create_test_bridge_event();
        let mut event2 = create_test_bridge_event();
        
        // Different tx_hash should produce different hash
        event2.tx_hash = H256::from_str("0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890").unwrap();
        
        assert_ne!(event1.hash(), event2.hash());
    }

    #[test]
    fn test_bridge_event_to_signing_message() {
        let event = create_test_bridge_event();
        let nonce = 1u64;
        let expiry = DateTime::from_timestamp(1640995500, 0).unwrap(); // Fixed expiry time
        let message = event.to_signing_message(nonce, expiry);
        
        assert!(!message.is_empty());
        
        // Message should be ABI-encoded data, so it should be a reasonable length
        assert!(message.len() > 32); // Should contain multiple 32-byte words
        
        // The message should be deterministic for the same inputs
        let message2 = event.to_signing_message(nonce, expiry);
        assert_eq!(message, message2);
    }

    #[test]
    fn test_bridge_event_data_token_burnt() {
        let event_data = BridgeEventData::TokenBurnt {
            from: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            to: Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
            amount: U256::from_dec_str("1000000000000000000").unwrap(),
            sender: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
        };
        
        match event_data {
            BridgeEventData::TokenBurnt { from, to, amount, sender } => {
                assert_eq!(from, Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap());
                assert_eq!(to, Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap());
                assert_eq!(amount, U256::from_dec_str("1000000000000000000").unwrap());
                assert_eq!(sender, Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap());
            }
            _ => panic!("Expected TokenBurnt variant"),
        }
    }

    #[test]
    fn test_bridge_event_data_tensor_locked() {
        let event_data = BridgeEventData::TensorLocked {
            user: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            amount: U256::from_dec_str("2000000000000000000").unwrap(),
            fee: U256::from_dec_str("20000000000000000").unwrap(),
            dest_address: Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
        };
        
        match event_data {
            BridgeEventData::TensorLocked { user, amount, fee, dest_address } => {
                assert_eq!(user, Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap());
                assert_eq!(amount, U256::from_dec_str("2000000000000000000").unwrap());
                assert_eq!(fee, U256::from_dec_str("20000000000000000").unwrap());
                assert_eq!(dest_address, Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap());
            }
            _ => panic!("Expected TensorLocked variant"),
        }
    }

    #[test]
    fn test_validator_signature_creation() {
        let signature = create_test_validator_signature();
        
        assert_eq!(signature.validator_id, "validator_1");
        assert_eq!(signature.chain_id, 1);
        assert!(signature.signature_data.nonce > 0);
        assert!(signature.signature_data.expiry > Utc::now());
        assert_ne!(signature.validator_address, Address::zero());
        assert_ne!(signature.event_hash, H256::zero());
        assert_ne!(signature.message_hash, H256::zero());
    }

    #[test]
    fn test_signature_data_creation() {
        let bridge_event = create_test_bridge_event();
        let signature_data = SignatureData {
            bridge_event: bridge_event.clone(),
            nonce: 42,
            expiry: Utc::now() + Duration::hours(1),
        };
        
        assert_eq!(signature_data.bridge_event.tx_hash, bridge_event.tx_hash);
        assert_eq!(signature_data.nonce, 42);
        assert!(signature_data.expiry > Utc::now());
    }

    #[test]
    fn test_ready_bridge_message_creation() {
        let bridge_event = create_test_bridge_event();
        let signature = create_test_validator_signature();
        
        let message = ReadyBridgeMessage {
            id: Uuid::new_v4(),
            event_hash: bridge_event.hash(),
            bridge_event: bridge_event.clone(),
            validator_signatures: vec![signature.clone()],
            created_at: Utc::now(),
            status: MessageStatus::ReadyForRelay,
        };
        
        assert_eq!(message.bridge_event.tx_hash, bridge_event.tx_hash);
        assert_eq!(message.validator_signatures.len(), 1);
        assert_eq!(message.validator_signatures[0].validator_id, signature.validator_id);
        assert_eq!(message.status, MessageStatus::ReadyForRelay);
    }

    #[test]
    fn test_aggregator_error_types() {
        let config_error = AggregatorError::Configuration("Invalid config".to_string());
        let signature_error = AggregatorError::SignatureVerification("Invalid signature".to_string());
        let internal_error = AggregatorError::Internal("Internal error".to_string());
        let hex_error = AggregatorError::HexParsing("Invalid hex".to_string());
        
        match config_error {
            AggregatorError::Configuration(msg) => assert_eq!(msg, "Invalid config"),
            _ => panic!("Expected Configuration error"),
        }
        
        match signature_error {
            AggregatorError::SignatureVerification(msg) => assert_eq!(msg, "Invalid signature"),
            _ => panic!("Expected SignatureVerification error"),
        }
        
        match internal_error {
            AggregatorError::Internal(msg) => assert_eq!(msg, "Internal error"),
            _ => panic!("Expected Internal error"),
        }
        
        match hex_error {
            AggregatorError::HexParsing(msg) => assert_eq!(msg, "Invalid hex"),
            _ => panic!("Expected HexParsing error"),
        }
    }

    #[test]
    fn test_aggregator_error_display() {
        let error = AggregatorError::Configuration("Test error".to_string());
        let error_string = format!("{}", error);
        assert!(error_string.contains("Test error"));
    }

    #[test]
    fn test_bridge_event_serialization() {
        let event = create_test_bridge_event();
        
        // Test that it can be serialized to JSON
        let json_result = serde_json::to_value(&event);
        assert!(json_result.is_ok());
        
        let json_value = json_result.unwrap();
        assert!(json_value.is_object());
        assert!(json_value.get("tx_hash").is_some());
        assert!(json_value.get("source_chain").is_some());
        assert!(json_value.get("dest_chain").is_some());
        assert!(json_value.get("bridge_type").is_some());
        assert!(json_value.get("event_data").is_some());
    }

    #[test]
    fn test_validator_signature_serialization() {
        let signature = create_test_validator_signature();
        
        // Test that it can be serialized to JSON
        let json_result = serde_json::to_value(&signature);
        assert!(json_result.is_ok());
        
        let json_value = json_result.unwrap();
        assert!(json_value.is_object());
        assert!(json_value.get("validator_id").is_some());
        assert!(json_value.get("signature").is_some());
        assert!(json_value.get("signature_data").is_some());
    }

    #[test]
    fn test_address_operations() {
        let addr1 = Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap();
        let addr2 = Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap();
        let zero_addr = Address::zero();
        
        assert_ne!(addr1, addr2);
        assert_ne!(addr1, zero_addr);
        assert_ne!(addr2, zero_addr);
    }

    #[test]
    fn test_u256_operations() {
        let amount1 = U256::from_dec_str("1000000000000000000").unwrap(); // 1 ETH
        let amount2 = U256::from_dec_str("2000000000000000000").unwrap(); // 2 ETH
        let zero_amount = U256::zero();
        
        assert!(amount1 > zero_amount);
        assert!(amount2 > amount1);
        assert_eq!(amount1 + amount1, amount2);
        
        // Test amount formatting
        assert_eq!(amount1.to_string(), "1000000000000000000");
    }

    #[test]
    fn test_h256_operations() {
        let hash1 = H256::from_str("0x1234567890123456789012345678901234567890123456789012345678901234").unwrap();
        let hash2 = H256::from_str("0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890").unwrap();
        let zero_hash = H256::zero();
        
        assert_ne!(hash1, hash2);
        assert_ne!(hash1, zero_hash);
        assert_ne!(hash2, zero_hash);
    }
}
