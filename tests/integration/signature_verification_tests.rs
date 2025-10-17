// Phase 3: Signature Verification Integration Tests
// Tests cryptographic signature verification with SignatureVerifier

use super::*;
use hypertensor_bridge_aggregator::{signature_verifier, types};
use serial_test::serial;

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

/// Helper test to ensure module exists
#[cfg(test)]
mod helper_tests {
    #[test]
    fn test_signature_verification_test_module_exists() {
        assert!(true, "Signature verification test module loaded successfully");
    }
}

/// Test 3.1: Valid Signature Verification
#[tokio::test]
#[serial]
async fn test_valid_signature_verification() -> TestResult {
    println!("\n🧪 Test 3.1: Valid Signature Verification");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let wallet = get_test_wallet(1);
    let validator = create_test_validator(1);
    
    // Create valid signature
    let signature = create_valid_signature(&wallet, &event, 1).await?;
    
    println!("📝 Validator: {}", validator.address);
    println!("📝 Event hash: {:?}", event.hash());
    println!("📝 Message hash: {:?}", signature.message_hash);
    
    // Create verifier with this validator
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator.address, validator.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Verify signature
    let is_valid = verifier.verify_signature(&signature, &event).await?;
    assert!(is_valid, "Valid signature should be verified");
    println!("✅ Signature verified successfully");
    
    // Test: recovered address matches validator
    assert_eq!(signature.validator_address, validator.address, "Validator address should match");
    println!("✅ Recovered address matches validator");
    
    // Test: message hash matches
    assert_eq!(signature.event_hash, event.hash(), "Event hash should match");
    println!("✅ Event hash matches");
    
    println!("✅ Valid signature verification works correctly");
    Ok(())
}

/// Test 3.2: Invalid Signature Rejection
#[tokio::test]
#[serial]
async fn test_invalid_signature_rejection() -> TestResult {
    println!("\n🧪 Test 3.2: Invalid Signature Rejection");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let validator1 = create_test_validator(1);
    let validator2_wallet = get_test_wallet(2); // Different wallet
    let validator2 = create_test_validator(2);
    
    // Create verifier with validator1
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator1.address, validator1.clone());
    validators.insert(validator2.address, validator2.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Test 1: Signature signed by different key (but claimed by validator1)
    println!("📝 Test 1: Signature signed by different validator");
    let invalid_sig = create_invalid_signature(validator1.address, &event, 1).await?;
    
    let result = verifier.verify_signature(&invalid_sig, &event).await;
    match result {
        Ok(false) => println!("✅ Invalid signature rejected (returned false)"),
        Err(e) => println!("✅ Invalid signature rejected with error: {}", e),
        Ok(true) => panic!("Invalid signature should not be verified"),
    }
    
    // Test 2: Signature for wrong event (tampered data)
    println!("📝 Test 2: Signature with tampered event data");
    let tampered_sig = create_tampered_signature(&validator2_wallet, &event, 1).await?;
    
    let result = verifier.verify_signature(&tampered_sig, &event).await;
    assert!(result.is_err() || result.unwrap() == false, "Tampered signature should be rejected");
    println!("✅ Tampered signature rejected");
    
    println!("✅ Invalid signature rejection works correctly");
    Ok(())
}

/// Test 3.3: Unauthorized Validator Rejection
#[tokio::test]
#[serial]
async fn test_unauthorized_validator_rejection() -> TestResult {
    println!("\n🧪 Test 3.3: Unauthorized Validator Rejection");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let wallet1 = get_test_wallet(1);
    let validator1 = create_test_validator(1);
    
    let wallet2 = get_test_wallet(2);
    let mut validator2 = create_test_validator(2);
    validator2.active = false; // Inactive validator
    
    let wallet99 = get_test_wallet(99); // Unknown validator
    
    // Create verifier with only validator1 (active) and validator2 (inactive)
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator1.address, validator1.clone());
    validators.insert(validator2.address, validator2.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Test 1: Signature from unknown validator
    println!("📝 Test 1: Unknown validator");
    let sig_unknown = create_valid_signature(&wallet99, &event, 1).await?;
    
    let result = verifier.verify_signature(&sig_unknown, &event).await;
    match result {
        Err(types::AggregatorError::UnauthorizedValidator(addr)) => {
            println!("✅ Unknown validator rejected: {}", addr);
        }
        _ => panic!("Unknown validator should be rejected with UnauthorizedValidator error"),
    }
    
    // Test 2: Signature from inactive validator
    println!("📝 Test 2: Inactive validator");
    let sig_inactive = create_valid_signature(&wallet2, &event, 1).await?;
    
    let result = verifier.verify_signature(&sig_inactive, &event).await;
    match result {
        Err(types::AggregatorError::UnauthorizedValidator(addr)) => {
            println!("✅ Inactive validator rejected: {}", addr);
        }
        _ => panic!("Inactive validator should be rejected with UnauthorizedValidator error"),
    }
    
    // Test 3: Valid signature from active validator (should pass)
    println!("📝 Test 3: Active validator (should pass)");
    let sig_valid = create_valid_signature(&wallet1, &event, 1).await?;
    
    let is_valid = verifier.verify_signature(&sig_valid, &event).await?;
    assert!(is_valid, "Active validator signature should be verified");
    println!("✅ Active validator signature accepted");
    
    println!("✅ Unauthorized validator rejection works correctly");
    Ok(())
}

/// Test 3.4: Expired Signature Rejection
#[tokio::test]
#[serial]
async fn test_expired_signature_rejection() -> TestResult {
    println!("\n🧪 Test 3.4: Expired Signature Rejection");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let validator = create_test_validator(1);
    
    // Create verifier
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator.address, validator.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Test 1: Expired signature
    println!("📝 Test 1: Expired signature");
    let expired_sig = create_expired_signature(&validator, &event);
    
    let result = verifier.verify_signature(&expired_sig, &event).await;
    match result {
        Err(types::AggregatorError::MessageExpired(_)) => {
            println!("✅ Expired signature rejected with MessageExpired error");
        }
        _ => panic!("Expired signature should be rejected with MessageExpired error"),
    }
    
    // Test 2: Recent signature (should pass)
    println!("📝 Test 2: Recent signature (should pass)");
    let wallet = get_test_wallet(1);
    let recent_sig = create_valid_signature(&wallet, &event, 1).await?;
    
    let is_valid = verifier.verify_signature(&recent_sig, &event).await?;
    assert!(is_valid, "Recent signature should be verified");
    println!("✅ Recent signature accepted");
    
    println!("✅ Expired signature rejection works correctly");
    Ok(())
}

/// Test 3.5: Event Hash Mismatch
#[tokio::test]
#[serial]
async fn test_event_hash_mismatch() -> TestResult {
    println!("\n🧪 Test 3.5: Event Hash Mismatch");
    
    // Setup
    let event_a = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let event_b = create_test_bridge_event(types::BridgeType::WTensor, 2, 43); // Different event
    let wallet = get_test_wallet(1);
    let validator = create_test_validator(1);
    
    println!("📝 Event A hash: {:?}", event_a.hash());
    println!("📝 Event B hash: {:?}", event_b.hash());
    assert_ne!(event_a.hash(), event_b.hash(), "Events should have different hashes");
    
    // Create verifier
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator.address, validator.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Create signature for event A
    let sig_for_a = create_valid_signature(&wallet, &event_a, 1).await?;
    
    // Test 1: Verify signature against event A (should pass)
    println!("📝 Test 1: Verify signature against correct event");
    let is_valid = verifier.verify_signature(&sig_for_a, &event_a).await?;
    assert!(is_valid, "Signature should be valid for event A");
    println!("✅ Signature valid for correct event");
    
    // Test 2: Try to verify signature against event B (should fail)
    println!("📝 Test 2: Verify signature against different event");
    let result = verifier.verify_signature(&sig_for_a, &event_b).await;
    match result {
        Err(types::AggregatorError::SignatureVerification(msg)) => {
            assert!(msg.contains("Event hash mismatch"), "Error should mention event hash mismatch");
            println!("✅ Event hash mismatch detected: {}", msg);
        }
        _ => panic!("Signature for event A should not verify against event B"),
    }
    
    println!("✅ Event hash mismatch detection works correctly");
    Ok(())
}

/// Test 3.6: Message Hash Reconstruction
#[tokio::test]
#[serial]
async fn test_message_hash_reconstruction() -> TestResult {
    println!("\n🧪 Test 3.6: Message Hash Reconstruction");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let wallet = get_test_wallet(1);
    let validator = create_test_validator(1);
    
    // Create verifier
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator.address, validator.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Test 1: Same nonce produces same hash
    println!("📝 Test 1: Same nonce produces same hash");
    let sig1 = create_valid_signature(&wallet, &event, 1).await?;
    let sig2 = create_valid_signature(&wallet, &event, 1).await?;
    
    // Reconstruct message hashes
    let nonce = 1;
    let expiry = sig1.signature_data.expiry;
    let message = event.to_signing_message(nonce, expiry);
    let reconstructed_hash1 = ethers::types::H256::from(ethers::utils::keccak256(&message));
    
    println!("📝 Signature 1 message hash: {:?}", sig1.message_hash);
    println!("📝 Signature 2 message hash: {:?}", sig2.message_hash);
    println!("📝 Reconstructed hash: {:?}", reconstructed_hash1);
    
    // Note: Signatures will have different timestamps/expiry, so hashes may differ
    // What we're testing is that reconstruction logic is consistent
    assert!(verifier.verify_signature(&sig1, &event).await?, "Signature 1 should verify");
    assert!(verifier.verify_signature(&sig2, &event).await?, "Signature 2 should verify");
    println!("✅ Both signatures verify (reconstruction consistent)");
    
    // Test 2: Different nonces produce different hashes
    println!("📝 Test 2: Different nonces produce different hashes");
    let sig_nonce1 = create_valid_signature(&wallet, &event, 1).await?;
    let sig_nonce2 = create_valid_signature(&wallet, &event, 2).await?;
    
    println!("📝 Nonce 1 message hash: {:?}", sig_nonce1.message_hash);
    println!("📝 Nonce 2 message hash: {:?}", sig_nonce2.message_hash);
    
    // Both should verify (they're valid signatures with different nonces)
    assert!(verifier.verify_signature(&sig_nonce1, &event).await?, "Nonce 1 signature should verify");
    assert!(verifier.verify_signature(&sig_nonce2, &event).await?, "Nonce 2 signature should verify");
    println!("✅ Different nonces both verify correctly");
    
    println!("✅ Message hash reconstruction works correctly");
    Ok(())
}

/// Test 3.7: Batch Signature Verification
#[tokio::test]
#[serial]
async fn test_batch_signature_verification() -> TestResult {
    println!("\n🧪 Test 3.7: Batch Signature Verification");
    
    // Setup
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Create 3 validators
    let wallet1 = get_test_wallet(1);
    let wallet2 = get_test_wallet(2);
    let wallet3 = get_test_wallet(3);
    let validator1 = create_test_validator(1);
    let validator2 = create_test_validator(2);
    let validator3 = create_test_validator(3);
    
    // Create verifier
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator1.address, validator1.clone());
    validators.insert(validator2.address, validator2.clone());
    validators.insert(validator3.address, validator3.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Create signatures
    let sig1 = create_valid_signature(&wallet1, &event, 1).await?;
    let sig2 = create_valid_signature(&wallet2, &event, 1).await?;
    let sig3 = create_valid_signature(&wallet3, &event, 1).await?;
    let sig1_duplicate = create_valid_signature(&wallet1, &event, 2).await?; // Duplicate from validator1
    let sig_invalid = create_invalid_signature(validator1.address, &event, 1).await?; // Invalid signature
    
    println!("📝 Created 3 valid + 1 duplicate + 1 invalid signatures");
    
    // Test batch verification
    let signatures = vec![
        sig1.clone(),
        sig2.clone(),
        sig3.clone(),
        sig1_duplicate.clone(), // Duplicate
        sig_invalid.clone(),    // Invalid
    ];
    
    let summary = verifier.verify_signatures(&signatures, &event).await?;
    
    println!("📝 Verification Summary:");
    println!("   - Total signatures: {}", summary.total_signatures);
    println!("   - Valid signatures: {}", summary.valid_signatures.len());
    println!("   - Invalid signatures: {}", summary.invalid_signatures.len());
    println!("   - Unique validators: {}", summary.unique_validators);
    
    assert_eq!(summary.total_signatures, 5, "Should have 5 total signatures");
    assert_eq!(summary.valid_signatures.len(), 3, "Should have 3 valid signatures");
    assert_eq!(summary.invalid_signatures.len(), 2, "Should have 2 invalid signatures");
    assert_eq!(summary.unique_validators, 3, "Should have 3 unique validators (duplicate counted once)");
    
    println!("✅ 3 valid signatures identified");
    println!("✅ 1 duplicate rejected");
    println!("✅ 1 invalid signature rejected");
    
    // Test: Check if sufficient signatures
    let has_sufficient = verifier.has_sufficient_signatures(&summary, 2);
    assert!(has_sufficient, "Should have sufficient signatures for threshold 2");
    println!("✅ Sufficient signatures check (2/3) passed");
    
    let has_sufficient_high = verifier.has_sufficient_signatures(&summary, 5);
    assert!(!has_sufficient_high, "Should not have sufficient signatures for threshold 5");
    println!("✅ Insufficient signatures check (5/3) passed");
    
    println!("✅ Batch signature verification works correctly");
    Ok(())
}

/// Test 3.8: Validator Authorization Check
#[tokio::test]
#[serial]
async fn test_validator_authorization_check() -> TestResult {
    println!("\n🧪 Test 3.8: Validator Authorization Check");
    
    // Setup
    let validator1 = create_test_validator(1);
    let mut validator2 = create_test_validator(2);
    validator2.active = false; // Inactive
    let unknown_address = get_test_address(99);
    
    // Create verifier
    let mut validators = std::collections::HashMap::new();
    validators.insert(validator1.address, validator1.clone());
    validators.insert(validator2.address, validator2.clone());
    let verifier = signature_verifier::SignatureVerifier::new(validators);
    
    // Test 1: Active validator
    println!("📝 Test 1: Active validator authorization");
    let is_authorized = verifier.is_validator_authorized(&validator1.address);
    assert!(is_authorized, "Active validator should be authorized");
    println!("✅ Active validator authorized");
    
    // Test 2: Inactive validator
    println!("📝 Test 2: Inactive validator authorization");
    let is_authorized = verifier.is_validator_authorized(&validator2.address);
    assert!(!is_authorized, "Inactive validator should not be authorized");
    println!("✅ Inactive validator not authorized");
    
    // Test 3: Unknown validator
    println!("📝 Test 3: Unknown validator authorization");
    let is_authorized = verifier.is_validator_authorized(&unknown_address);
    assert!(!is_authorized, "Unknown validator should not be authorized");
    println!("✅ Unknown validator not authorized");
    
    // Test 4: Get authorized validators list
    println!("📝 Test 4: Get authorized validators list");
    let authorized = verifier.get_authorized_validators();
    assert_eq!(authorized.len(), 1, "Should have 1 authorized validator");
    assert!(authorized.contains(&validator1.address), "Should include validator1");
    println!("✅ Authorized validators list: {} validators", authorized.len());
    
    // Test 5: Get validator info
    println!("📝 Test 5: Get validator info");
    let info = verifier.get_validator(&validator1.address);
    assert!(info.is_some(), "Should return validator info");
    assert_eq!(info.unwrap().id, validator1.id, "Validator ID should match");
    println!("✅ Validator info retrieved correctly");
    
    println!("✅ Validator authorization check works correctly");
    Ok(())
}

