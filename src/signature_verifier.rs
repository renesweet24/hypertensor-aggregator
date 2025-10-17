use crate::types::{AggregatorError, ValidatorSignature, BridgeEvent, ValidatorConfig};
use ethers::types::{Address, H256, Signature};
use ethers::utils::{hash_message, keccak256};
use std::collections::HashMap;
use tracing::{debug, warn, error};
use chrono::Utc;

/// Signature verification service
pub struct SignatureVerifier {
    validators: HashMap<Address, ValidatorConfig>,
}

impl SignatureVerifier {
    /// Create a new signature verifier
    pub fn new(validators: HashMap<Address, ValidatorConfig>) -> Self {
        Self { validators }
    }

    /// Update validator list
    #[allow(dead_code)]
    pub fn update_validators(&mut self, validators: HashMap<Address, ValidatorConfig>) {
        self.validators = validators;
    }

    /// Verify a validator signature
    pub async fn verify_signature(
        &self, 
        signature: &ValidatorSignature,
        bridge_event: &BridgeEvent
    ) -> Result<bool, AggregatorError> {
        
        // 1. Check if validator is authorized
        let validator = self.validators.get(&signature.validator_address)
            .ok_or_else(|| AggregatorError::UnauthorizedValidator(signature.validator_address))?;

        if !validator.active {
            return Err(AggregatorError::UnauthorizedValidator(signature.validator_address));
        }

        // 2. Verify signature hasn't expired
        if signature.signature_data.expiry < Utc::now() {
            return Err(AggregatorError::MessageExpired(signature.event_hash));
        }

        // 3. Verify event hash matches
        let expected_event_hash = bridge_event.hash();
        if signature.event_hash != expected_event_hash {
            return Err(AggregatorError::SignatureVerification(
                "Event hash mismatch".to_string()
            ));
        }

        // 4. Reconstruct the message that should have been signed
        let message = bridge_event.to_signing_message(
            signature.signature_data.nonce,
            signature.signature_data.expiry
        );
        let message_hash = keccak256(&message);
        let expected_message_hash = H256::from(message_hash);

        // 5. Verify message hash matches
        if signature.message_hash != expected_message_hash {
            return Err(AggregatorError::SignatureVerification(
                "Message hash mismatch".to_string()
            ));
        }

        // 6. Verify the cryptographic signature
        let is_valid = self.verify_ecdsa_signature(
            &signature.signature,
            expected_message_hash,
            signature.validator_address
        )?;

        if is_valid {
            debug!("Signature verification successful for validator: {}", signature.validator_id);
        } else {
            warn!("Signature verification failed for validator: {}", signature.validator_id);
        }

        Ok(is_valid)
    }

    /// Verify ECDSA signature
    fn verify_ecdsa_signature(
        &self,
        signature: &Signature,
        message_hash: H256,
        expected_signer: Address
    ) -> Result<bool, AggregatorError> {
        
        // Ethereum uses the "Ethereum Signed Message" prefix
        let eth_message_hash = hash_message(message_hash.as_bytes());
        
        match signature.recover(eth_message_hash) {
            Ok(recovered_address) => {
                let is_valid = recovered_address == expected_signer;
                
                if !is_valid {
                    debug!(
                        "Signature recovery mismatch: expected {}, recovered {}",
                        expected_signer,
                        recovered_address
                    );
                }
                
                Ok(is_valid)
            }
            Err(e) => {
                error!("Failed to recover signature: {}", e);
                Err(AggregatorError::SignatureVerification(
                    format!("Signature recovery failed: {}", e)
                ))
            }
        }
    }

    /// Verify multiple signatures for the same event
    #[allow(dead_code)]
    pub async fn verify_signatures(
        &self,
        signatures: &[ValidatorSignature],
        bridge_event: &BridgeEvent
    ) -> Result<VerificationSummary, AggregatorError> {
        
        let mut valid_signatures = Vec::new();
        let mut invalid_signatures = Vec::new();
        let mut seen_validators = HashMap::new();

        for signature in signatures {
            // Check for duplicate signatures from same validator
            if seen_validators.contains_key(&signature.validator_address) {
                invalid_signatures.push(InvalidSignature {
                    signature: signature.clone(),
                    reason: "Duplicate signature from validator".to_string(),
                });
                continue;
            }
            seen_validators.insert(signature.validator_address, signature.validator_id.clone());

            // Verify the signature
            match self.verify_signature(signature, bridge_event).await {
                Ok(true) => valid_signatures.push(signature.clone()),
                Ok(false) => {
                    invalid_signatures.push(InvalidSignature {
                        signature: signature.clone(),
                        reason: "Signature verification failed".to_string(),
                    });
                }
                Err(e) => {
                    invalid_signatures.push(InvalidSignature {
                        signature: signature.clone(),
                        reason: e.to_string(),
                    });
                }
            }
        }

        Ok(VerificationSummary {
            total_signatures: signatures.len(),
            valid_signatures,
            invalid_signatures,
            unique_validators: seen_validators.len(),
        })
    }

    /// Check if enough valid signatures are present
    #[allow(dead_code)]
    pub fn has_sufficient_signatures(
        &self,
        verification_summary: &VerificationSummary,
        required_signatures: usize
    ) -> bool {
        verification_summary.valid_signatures.len() >= required_signatures
    }

    /// Get validator information
    #[allow(dead_code)]
    pub fn get_validator(&self, address: &Address) -> Option<&ValidatorConfig> {
        self.validators.get(address)
    }

    /// Check if validator is authorized and active
    #[allow(dead_code)]
    pub fn is_validator_authorized(&self, address: &Address) -> bool {
        self.validators.get(address)
            .map(|v| v.active)
            .unwrap_or(false)
    }

    /// Get all authorized validator addresses
    pub fn get_authorized_validators(&self) -> Vec<Address> {
        self.validators.iter()
            .filter(|(_, config)| config.active)
            .map(|(address, _)| *address)
            .collect()
    }

    /// Validate message timing
    pub fn validate_message_timing(
        &self,
        signature: &ValidatorSignature,
        max_age_seconds: u64
    ) -> Result<(), AggregatorError> {
        
        let now = Utc::now();
        let message_age = now.signed_duration_since(signature.timestamp).num_seconds() as u64;
        
        if message_age > max_age_seconds {
            return Err(AggregatorError::MessageExpired(signature.event_hash));
        }

        if signature.signature_data.expiry < now {
            return Err(AggregatorError::MessageExpired(signature.event_hash));
        }

        Ok(())
    }
}

/// Summary of signature verification results
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct VerificationSummary {
    pub total_signatures: usize,
    pub valid_signatures: Vec<ValidatorSignature>,
    pub invalid_signatures: Vec<InvalidSignature>,
    pub unique_validators: usize,
}

/// Invalid signature with reason
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct InvalidSignature {
    pub signature: ValidatorSignature,
    pub reason: String,
}

impl VerificationSummary {
    /// Check if verification was successful
    #[allow(dead_code)]
    pub fn is_successful(&self, required_signatures: usize) -> bool {
        self.valid_signatures.len() >= required_signatures
    }

    /// Get success rate
    #[allow(dead_code)]
    pub fn success_rate(&self) -> f64 {
        if self.total_signatures == 0 {
            return 0.0;
        }
        self.valid_signatures.len() as f64 / self.total_signatures as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ValidatorConfig;
    use ethers::types::{Address, U256};
    use std::collections::HashMap;
    use std::str::FromStr;
    // Removed unused uuid import

    fn create_test_validators_hashmap() -> HashMap<Address, ValidatorConfig> {
        let mut validators = HashMap::new();
        
        validators.insert(
            Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            ValidatorConfig {
                id: "validator_1".to_string(),
                address: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
                public_key: "0x04f8f3b3e1e2d5c4a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4".to_string(),
                stake_amount: U256::from_dec_str("100000000000000000000000").unwrap(),
                active: true,
            }
        );
        
        validators.insert(
            Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
            ValidatorConfig {
                id: "validator_2".to_string(),
                address: Address::from_str("0x8ba1f109551bD432803012645aac136c22C177e9").unwrap(),
                public_key: "0x04a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6".to_string(),
                stake_amount: U256::from_dec_str("100000000000000000000000").unwrap(),
                active: true,
            }
        );
        
        validators.insert(
            Address::from_str("0x1aE0EA34a72D944a8C7603FfB3eC30a6669E454C").unwrap(),
            ValidatorConfig {
                id: "validator_3".to_string(),
                address: Address::from_str("0x1aE0EA34a72D944a8C7603FfB3eC30a6669E454C").unwrap(),
                public_key: "0x04c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0".to_string(),
                stake_amount: U256::from_dec_str("100000000000000000000000").unwrap(),
                active: true,
            }
        );
        
        validators
    }


    #[test]
    fn test_signature_verifier_creation() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map.clone());
        
        assert_eq!(verifier.validators.len(), 3);
        
        // Check that all validators are loaded
        for (address, _) in &validators_map {
            assert!(verifier.validators.contains_key(address));
        }
    }

    #[test]
    fn test_signature_verifier_validator_lookup() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map);
        
        let validator_address = Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap();
        let validator = verifier.validators.get(&validator_address);
        
        assert!(validator.is_some());
        let validator = validator.unwrap();
        assert_eq!(validator.id, "validator_1");
        assert_eq!(validator.address, validator_address);
        assert!(validator.active);
    }

    #[test]
    fn test_signature_verifier_unknown_validator() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map);
        
        let unknown_address = Address::from_str("0x0000000000000000000000000000000000000001").unwrap();
        let validator = verifier.validators.get(&unknown_address);
        
        assert!(validator.is_none());
    }

    #[test]
    fn test_signature_verifier_empty_validators() {
        let validators_map = HashMap::new();
        let verifier = SignatureVerifier::new(validators_map);
        
        assert_eq!(verifier.validators.len(), 0);
    }

    #[test]
    fn test_signature_verifier_single_validator() {
        let mut validators_map = HashMap::new();
        validators_map.insert(
            Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
            ValidatorConfig {
                id: "single_validator".to_string(),
                address: Address::from_str("0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4").unwrap(),
                public_key: "0x04test_key".to_string(),
                stake_amount: U256::from_dec_str("50000000000000000000000").unwrap(),
                active: true,
            }
        );
        
        let verifier = SignatureVerifier::new(validators_map);
        
        assert_eq!(verifier.validators.len(), 1);
    }

    #[test]
    fn test_signature_verifier_validator_addresses_unique() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map);
        
        let addresses: Vec<Address> = verifier.validators.keys().cloned().collect();
        let mut unique_addresses = addresses.clone();
        unique_addresses.sort();
        unique_addresses.dedup();
        
        // All addresses should be unique
        assert_eq!(addresses.len(), unique_addresses.len());
    }

    #[test]
    fn test_signature_verifier_stake_amounts() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map);
        
        for validator in verifier.validators.values() {
            assert!(validator.stake_amount > U256::zero());
            assert_eq!(validator.stake_amount, U256::from_dec_str("100000000000000000000000").unwrap());
        }
    }

    #[test]
    fn test_signature_verifier_public_keys() {
        let validators_map = create_test_validators_hashmap();
        let verifier = SignatureVerifier::new(validators_map);
        
        for validator in verifier.validators.values() {
            assert!(!validator.public_key.is_empty());
            assert!(validator.public_key.starts_with("0x04"));
        }
    }
}
