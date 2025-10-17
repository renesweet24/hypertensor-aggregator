// Test data factory for creating test signatures, events, and validators

use chrono::{Duration, Utc};
use ethers::signers::{LocalWallet, Signer};
use ethers::types::{Address, H256, Signature, U256};
use ethers::utils::keccak256;
use uuid::Uuid;
use hypertensor_bridge_aggregator::types;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Generate deterministic test wallet from index (0-255)
pub fn get_test_wallet(index: u8) -> LocalWallet {
    // Create a deterministic private key from the index
    let mut key_bytes = [0u8; 32];
    key_bytes[31] = index; // Use index as last byte
    // Add some entropy to make it a valid private key
    key_bytes[0] = 0xab;
    key_bytes[1] = 0xcd;
    key_bytes[2] = 0xef;
    
    LocalWallet::from_bytes(&key_bytes).expect("Valid private key")
}

/// Generate deterministic test address from index
pub fn get_test_address(index: u8) -> Address {
    get_test_wallet(index).address()
}

/// Create a test validator configuration
pub fn create_test_validator(index: u8) -> types::ValidatorConfig {
    let wallet = get_test_wallet(index);
    let address = wallet.address();
    
    types::ValidatorConfig {
        id: format!("test_validator_{}", address), // Use address for consistency with signatures
        address,
        public_key: format!("0x04test_public_key_{}", index),
        stake_amount: U256::from_dec_str("100000000000000000000000").unwrap(), // 100k tokens
        active: true,
    }
}

/// Create a test bridge event
pub fn create_test_bridge_event(
    bridge_type: types::BridgeType,
    source_chain: u64,
    dest_chain: u64,
) -> types::BridgeEvent {
    let tx_hash = H256::random();
    let from_address = Address::random();
    let to_address = Address::random();
    let amount = U256::from_dec_str("1000000000000000000").unwrap(); // 1 token

    let event_data = match bridge_type {
        types::BridgeType::WTensor => types::BridgeEventData::TokenBurnt {
            from: from_address,
            to: to_address,
            amount,
            sender: from_address,
        },
        types::BridgeType::Hypertensor => types::BridgeEventData::TensorLocked {
            user: from_address,
            amount,
            fee: U256::from_dec_str("10000000000000000").unwrap(), // 0.01 token fee
            dest_address: to_address,
        },
    };

    types::BridgeEvent {
        tx_hash,
        source_chain,
        dest_chain,
        bridge_type,
        event_data,
        block_number: 12345,
        timestamp: Utc::now(),
    }
}

/// Create a message hash for a bridge event (for testing)
pub fn create_message_hash(
    tx_hash: H256,
    source_chain: u64,
    dest_chain: u64,
    amount: U256,
) -> H256 {
    let encoded = ethers::abi::encode(&[
        ethers::abi::Token::FixedBytes(tx_hash.as_bytes().to_vec()),
        ethers::abi::Token::Uint(source_chain.into()),
        ethers::abi::Token::Uint(dest_chain.into()),
        ethers::abi::Token::Uint(amount),
    ]);
    H256::from(keccak256(encoded))
}

/// Create a valid signature for a bridge event
pub async fn create_valid_signature(
    validator_wallet: &LocalWallet,
    event: &types::BridgeEvent,
    nonce: u64,
) -> Result<types::ValidatorSignature, BoxError> {
    let expiry = Utc::now() + Duration::minutes(5);
    
    // Create the message that needs to be signed
    let message = event.to_signing_message(nonce, expiry);
    let message_hash = H256::from(keccak256(&message));
    
    // Sign with Ethereum prefix
    let signature = validator_wallet.sign_message(&message_hash.as_bytes()).await?;
    
    Ok(types::ValidatorSignature {
        id: Uuid::new_v4(),
        validator_id: format!("test_validator_{}", validator_wallet.address()),
        validator_address: validator_wallet.address(),
        signature,
        event_hash: event.hash(),
        message_hash,
        chain_id: event.source_chain,
        timestamp: Utc::now(),
        signature_data: crate::types::SignatureData {
            bridge_event: event.clone(),
            nonce,
            expiry,
        },
    })
}

/// Create an expired signature
pub fn create_expired_signature(
    validator: &types::ValidatorConfig,
    event: &types::BridgeEvent,
) -> types::ValidatorSignature {
    let expiry = Utc::now() - Duration::minutes(5); // Expired 5 minutes ago
    let nonce = 1;
    
    let message = event.to_signing_message(nonce, expiry);
    let message_hash = H256::from(keccak256(&message));
    
    // Create a dummy signature (invalid, but that's okay for expired test)
    let signature = Signature {
        r: U256::from(1),
        s: U256::from(2),
        v: 27,
    };
    
    types::ValidatorSignature {
        id: Uuid::new_v4(),
        validator_id: validator.id.clone(),
        validator_address: validator.address,
        signature,
        event_hash: event.hash(),
        message_hash,
        chain_id: event.source_chain,
        timestamp: Utc::now() - Duration::minutes(10), // Old timestamp
        signature_data: types::SignatureData {
            bridge_event: event.clone(),
            nonce,
            expiry,
        },
    }
}

/// Create an invalid signature (wrong signer)
pub async fn create_invalid_signature(
    validator_address: Address,
    event: &types::BridgeEvent,
    nonce: u64,
) -> Result<types::ValidatorSignature, BoxError> {
    let expiry = Utc::now() + Duration::minutes(5);
    
    // Create the message
    let message = event.to_signing_message(nonce, expiry);
    let message_hash = H256::from(keccak256(&message));
    
    // Sign with a DIFFERENT wallet than the validator
    let wrong_wallet = get_test_wallet(99); // Different validator
    let signature = wrong_wallet.sign_message(&message_hash.as_bytes()).await?;
    
    // But claim it's from the original validator
    Ok(types::ValidatorSignature {
        id: Uuid::new_v4(),
        validator_id: format!("test_validator_{}", validator_address),
        validator_address, // Claimed address
        signature, // But signed by different address!
        event_hash: event.hash(),
        message_hash,
        chain_id: event.source_chain,
        timestamp: Utc::now(),
        signature_data: types::SignatureData {
            bridge_event: event.clone(),
            nonce,
            expiry,
        },
    })
}

/// Create a tampered signature (modified event data after signing)
pub async fn create_tampered_signature(
    validator_wallet: &LocalWallet,
    event: &types::BridgeEvent,
    nonce: u64,
) -> Result<types::ValidatorSignature, BoxError> {
    let expiry = Utc::now() + Duration::minutes(5);
    
    // Sign the original event
    let message = event.to_signing_message(nonce, expiry);
    let message_hash = H256::from(keccak256(&message));
    let signature = validator_wallet.sign_message(&message_hash.as_bytes()).await?;
    
    // But create a MODIFIED event (different amount)
    let mut tampered_event = event.clone();
    match &mut tampered_event.event_data {
        types::BridgeEventData::TokenBurnt { amount, .. } => {
            *amount = U256::from_dec_str("1000000000000000000000").unwrap(); // 1000x more!
        }
        types::BridgeEventData::TensorLocked { amount, .. } => {
            *amount = U256::from_dec_str("1000000000000000000000").unwrap(); // 1000x more!
        }
    }
    
    // Signature is for original event, but we're submitting with tampered data
    Ok(types::ValidatorSignature {
        id: Uuid::new_v4(),
        validator_id: format!("test_validator_{}", validator_wallet.address()),
        validator_address: validator_wallet.address(),
        signature,
        event_hash: tampered_event.hash(), // Wrong hash!
        message_hash,
        chain_id: tampered_event.source_chain,
        timestamp: Utc::now(),
        signature_data: types::SignatureData {
            bridge_event: tampered_event, // Tampered!
            nonce,
            expiry,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deterministic_wallet_generation() {
        let wallet1 = get_test_wallet(1);
        let wallet2 = get_test_wallet(1);
        let wallet3 = get_test_wallet(2);

        // Same index should produce same wallet
        assert_eq!(wallet1.address(), wallet2.address());

        // Different index should produce different wallet
        assert_ne!(wallet1.address(), wallet3.address());
    }

    #[test]
    fn test_test_validator_creation() {
        let validator = create_test_validator(1);
        let expected_address = get_test_address(1);

        assert_eq!(validator.id, format!("test_validator_{}", expected_address));
        assert_eq!(validator.address, expected_address);
        assert!(validator.active);
        assert!(validator.stake_amount > U256::zero());
    }

    #[test]
    fn test_test_bridge_event_creation() {
        let event = create_test_bridge_event(
            types::BridgeType::WTensor,
            1, // Ethereum
            42, // Hypertensor
        );

        assert_eq!(event.source_chain, 1);
        assert_eq!(event.dest_chain, 42);
        assert_eq!(event.bridge_type, types::BridgeType::WTensor);
    }

    #[tokio::test]
    async fn test_valid_signature_creation() {
        let wallet = get_test_wallet(1);
        let event = create_test_bridge_event(
            types::BridgeType::WTensor,
            1,
            42,
        );

        let signature = create_valid_signature(&wallet, &event, 1).await.unwrap();

        assert_eq!(signature.validator_address, wallet.address());
        assert_eq!(signature.event_hash, event.hash());
        assert!(signature.signature_data.expiry > Utc::now());
    }

    #[test]
    fn test_expired_signature_creation() {
        let validator = create_test_validator(1);
        let event = create_test_bridge_event(
            types::BridgeType::WTensor,
            1,
            42,
        );

        let signature = create_expired_signature(&validator, &event);

        // Should be expired
        assert!(signature.signature_data.expiry < Utc::now());
        assert!(signature.timestamp < Utc::now() - Duration::minutes(5));
    }
}

