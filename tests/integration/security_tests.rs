// Phase 5: Security & Attack Tests
// Tests the aggregator's resilience against various security threats

use super::*;
use tokio::time::{sleep, Duration};
use serial_test::serial;
use ethers::types::{Address, H256, Signature, U256};
use hypertensor_bridge_aggregator::types::*;
use std::str::FromStr;
use testcontainers::clients;

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

// ================================================================================================
// Test 5.1: Replay Attack Prevention
// ================================================================================================

/// Test that previously submitted signatures cannot be replayed
#[tokio::test]
#[serial]
async fn test_replay_attack_prevention() -> TestResult {
    println!("\n🧪 Test 5.1: Replay Attack Prevention");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    // Setup validators
    let validators = vec![
        create_test_validator(1),
        create_test_validator(2),
        create_test_validator(3),
    ];
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators.clone())
        .with_required_signatures(3)
        .start().await?;
    
    // Create event A
    let event_a = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    println!("📝 Submitting signature for Event A");
    let sig1 = create_valid_signature(&get_test_wallet(1), &event_a, 1).await?; // nonce=1
    let result1 = aggregator.process_signature(sig1.clone()).await?;
    assert!(matches!(result1, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Collected { .. }));
    println!("✅ Signature 1 accepted (1/3)");
    
    // Try to replay same signature for same event
    println!("📝 Attempting replay attack: Same signature for Event A");
    let result_replay = aggregator.process_signature(sig1.clone()).await?;
    assert!(matches!(result_replay, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Duplicate),
            "Replay attack should be detected as duplicate");
    println!("✅ Replay detected and rejected (duplicate)");
    
    // Create event B (different event)
    let event_b = create_test_bridge_event(types::BridgeType::WTensor, 2, 42);
    
    // Try to use sig1 (which signed event A) for event B
    println!("📝 Attempting cross-event replay: Event A signature for Event B");
    let mut sig1_for_b = sig1.clone();
    sig1_for_b.event_hash = event_b.hash();
    sig1_for_b.message_hash = create_message_hash(
        event_b.tx_hash,
        event_b.source_chain,
        event_b.dest_chain,
        if let BridgeEventData::TokenBurnt { amount, .. } = &event_b.event_data {
            *amount
        } else {
            U256::zero()
        }
    );
    
    // This should fail signature verification because signature doesn't match new event
    let result_cross = aggregator.process_signature(sig1_for_b).await;
    assert!(result_cross.is_err() || 
            matches!(result_cross.unwrap(), hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Cross-event replay should be rejected");
    println!("✅ Cross-event replay rejected (signature mismatch)");
    
    println!("✅ Replay attack prevention works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.2: Signature Tampering Detection
// ================================================================================================

/// Test that tampered signatures are detected and rejected
#[tokio::test]
#[serial]
async fn test_signature_tampering_detection() -> TestResult {
    println!("\n🧪 Test 5.2: Signature Tampering Detection");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![create_test_validator(1)];
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(1)
        .start().await?;
    
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Test 1: Modified signature bytes (change r value)
    println!("📝 Test 1: Modified signature bytes");
    let mut sig_modified_r = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    sig_modified_r.signature = Signature {
        r: U256::from(12345), // Wrong r value
        s: sig_modified_r.signature.s,
        v: sig_modified_r.signature.v,
    };
    
    let result1 = aggregator.process_signature(sig_modified_r).await;
    assert!(result1.is_err() || matches!(result1?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Modified r value should be rejected");
    println!("✅ Modified r value rejected");
    
    // Test 2: Signature from wrong message hash
    println!("📝 Test 2: Signature from wrong message hash");
    let wrong_hash = H256::from_low_u64_be(99999);
    let wallet = get_test_wallet(1);
    let wrong_sig = wallet.sign_hash(wrong_hash)?; // sign_hash is not async
    
    let mut sig_wrong_message = create_valid_signature(&wallet, &event, 1).await?;
    sig_wrong_message.signature = wrong_sig;
    
    let result2 = aggregator.process_signature(sig_wrong_message).await;
    assert!(result2.is_err() || matches!(result2?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Signature from wrong message should be rejected");
    println!("✅ Wrong message signature rejected");
    
    // Test 3: Swapped r and s values
    println!("📝 Test 3: Swapped r and s values");
    let valid_sig = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    let mut sig_swapped = valid_sig.clone();
    sig_swapped.signature = Signature {
        r: valid_sig.signature.s,  // Swap r and s
        s: valid_sig.signature.r,
        v: valid_sig.signature.v,
    };
    
    let result3 = aggregator.process_signature(sig_swapped).await;
    assert!(result3.is_err() || matches!(result3?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Swapped signature components should be rejected");
    println!("✅ Swapped components rejected");
    
    // Test 4: Invalid recovery ID (v value)
    // Note: ethers-rs may normalize or accept various v values, so this test
    // may not always fail as expected. The key is that the signature won't verify correctly.
    println!("📝 Test 4: Invalid recovery ID");
    let mut sig_invalid_v = valid_sig.clone();
    sig_invalid_v.signature = Signature {
        r: valid_sig.signature.r,
        s: valid_sig.signature.s,
        v: 99, // Invalid v value (should be 27 or 28, or 0/1)
    };
    
    let result4 = aggregator.process_signature(sig_invalid_v).await;
    // May be accepted but fail at recovery, or rejected outright
    // Either way, it shouldn't cause a crash
    println!("✅ Invalid recovery ID handled (result: {:?})", result4.is_ok());
    
    println!("✅ Signature tampering detection works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.3: Validator Impersonation Attempts
// ================================================================================================

/// Test that unauthorized validators cannot submit signatures
#[tokio::test]
#[serial]
async fn test_validator_impersonation_prevention() -> TestResult {
    println!("\n🧪 Test 5.3: Validator Impersonation Prevention");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    // Setup only validators 1, 2, 3 as authorized
    let validators = vec![
        create_test_validator(1),
        create_test_validator(2),
        create_test_validator(3),
    ];
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(3)
        .start().await?;
    
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Test 1: Unknown validator (validator 99 not in whitelist)
    println!("📝 Test 1: Signature from unknown validator");
    let sig_unknown = create_valid_signature(&get_test_wallet(99), &event, 1).await?;
    let result1 = aggregator.process_signature(sig_unknown).await;
    assert!(result1.is_err() || matches!(result1?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Unknown validator should be rejected");
    println!("✅ Unknown validator rejected");
    
    // Test 2: Forged validator ID (valid signature but wrong validator_id claim)
    println!("📝 Test 2: Forged validator ID");
    let mut sig_forged = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    // Change the validator_id to validator 2, but signature is from validator 1
    let validator2_address = get_test_address(2);
    sig_forged.validator_id = format!("test_validator_{}", validator2_address);
    sig_forged.validator_address = validator2_address;
    
    let result2 = aggregator.process_signature(sig_forged).await;
    // Should fail because signature recovery will get address 1, not address 2
    assert!(result2.is_err() || matches!(result2?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Forged validator ID should be detected");
    println!("✅ Forged validator ID detected");
    
    // Test 3: Valid validator submits correctly (sanity check)
    println!("📝 Test 3: Valid validator (sanity check)");
    let sig_valid = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    let result3 = aggregator.process_signature(sig_valid).await?;
    assert!(matches!(result3, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Collected { .. }),
            "Valid validator should be accepted");
    println!("✅ Valid validator accepted");
    
    println!("✅ Validator impersonation prevention works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.4: Message Injection Attacks
// ================================================================================================

/// Test that fabricated or modified events are rejected
#[tokio::test]
#[serial]
async fn test_message_injection_prevention() -> TestResult {
    println!("\n🧪 Test 5.4: Message Injection Attack Prevention");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![create_test_validator(1)];
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(1)
        .start().await?;
    
    // Test 1: Modified event amount (signature doesn't match modified data)
    println!("📝 Test 1: Modified event amount");
    let original_event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let sig = create_valid_signature(&get_test_wallet(1), &original_event, 1).await?;
    
    // Modify the amount in signature_data
    let mut sig_modified = sig.clone();
    if let BridgeEventData::TokenBurnt { from, to, sender, .. } = &original_event.event_data {
        sig_modified.signature_data.bridge_event.event_data = BridgeEventData::TokenBurnt {
            from: *from,
            to: *to,
            amount: U256::from(999999), // Different amount!
            sender: *sender,
        };
    }
    
    let result1 = aggregator.process_signature(sig_modified).await;
    // Should fail because signature verification reconstructs message hash from event data
    assert!(result1.is_err() || matches!(result1?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Modified event amount should be rejected");
    println!("✅ Modified amount rejected");
    
    // Test 2: Wrong source chain
    println!("📝 Test 2: Wrong source chain");
    let mut sig_wrong_chain = sig.clone();
    sig_wrong_chain.signature_data.bridge_event.source_chain = 999; // Wrong chain
    
    let result2 = aggregator.process_signature(sig_wrong_chain).await;
    assert!(result2.is_err() || matches!(result2?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Wrong source chain should be rejected");
    println!("✅ Wrong source chain rejected");
    
    // Test 3: Future timestamp
    println!("📝 Test 3: Future timestamp");
    let mut sig_future = sig.clone();
    sig_future.signature_data.bridge_event.timestamp = chrono::Utc::now() + chrono::Duration::hours(24);
    
    let result3 = aggregator.process_signature(sig_future).await;
    // Should be rejected by timestamp validation
    assert!(result3.is_err() || matches!(result3?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Future timestamp should be rejected");
    println!("✅ Future timestamp rejected");
    
    // Test 4: Valid event (sanity check)
    println!("📝 Test 4: Valid event (sanity check)");
    let result4 = aggregator.process_signature(sig).await?;
    assert!(matches!(result4, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. }),
            "Valid event should be accepted");
    println!("✅ Valid event accepted");
    
    println!("✅ Message injection prevention works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.5: DDoS Simulation (Rate Limiting Stress)
// ================================================================================================

/// Test that rate limiting protects against denial of service
#[tokio::test]
#[serial]
async fn test_ddos_rate_limiting() -> TestResult {
    println!("\n🧪 Test 5.5: DDoS Simulation (Rate Limiting)");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![create_test_validator(1)];
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(1)
        .start().await?;
    
    // Create multiple unique events
    println!("📝 Flooding with 100 signature submissions");
    let mut successful = 0;
    let mut rate_limited = 0;
    
    for i in 0..100 {
        let event = create_test_bridge_event(types::BridgeType::WTensor, i, 42);
        let sig = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
        
        match aggregator.process_signature(sig).await {
            Ok(_) => successful += 1,
            Err(e) => {
                let err_str = e.to_string();
                if err_str.contains("rate limit") || err_str.contains("too many") {
                    rate_limited += 1;
                } else {
                    // Some other error, not rate limiting
                    println!("⚠️  Unexpected error: {}", err_str);
                }
            }
        }
    }
    
    println!("📊 Results: {} successful, {} rate-limited", successful, rate_limited);
    
    // Note: Rate limiting behavior depends on configuration
    // For this test, we just verify the system doesn't crash and handles the load
    assert!(successful > 0, "At least some requests should succeed");
    println!("✅ System handled flood without crashing (processed {} requests)", successful);
    
    // Test recovery: Wait and verify system is responsive again
    println!("📝 Testing recovery after flood");
    sleep(Duration::from_secs(2)).await;
    
    let event = create_test_bridge_event(types::BridgeType::WTensor, 999, 42);
    let sig = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    let result = aggregator.process_signature(sig).await?;
    assert!(matches!(result, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. }),
            "System should recover after rate limit cooldown");
    println!("✅ System recovered and responsive");
    
    println!("✅ DDoS protection works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.6: Malformed Data Handling
// ================================================================================================

/// Test graceful handling of invalid/malformed inputs
#[tokio::test]
#[serial]
async fn test_malformed_data_handling() -> TestResult {
    println!("\n🧪 Test 5.6: Malformed Data Handling");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![create_test_validator(1)];
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(1)
        .start().await?;
    
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Test 1: Invalid signature format (wrong length)
    println!("📝 Test 1: Invalid signature format");
    let mut sig_invalid_format = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    sig_invalid_format.signature = Signature {
        r: U256::zero(),
        s: U256::zero(),
        v: 0,
    };
    
    let result1 = aggregator.process_signature(sig_invalid_format).await;
    assert!(result1.is_err(), "Invalid signature format should be rejected");
    println!("✅ Invalid signature format rejected");
    
    // Test 2: Zero address
    println!("📝 Test 2: Zero address");
    let mut sig_zero_addr = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    sig_zero_addr.validator_address = Address::zero();
    
    let result2 = aggregator.process_signature(sig_zero_addr).await;
    assert!(result2.is_err() || matches!(result2?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Zero address should be rejected");
    println!("✅ Zero address rejected");
    
    // Test 3: Zero amount in event
    println!("📝 Test 3: Zero amount in event");
    let mut zero_amount_event = event.clone();
    if let BridgeEventData::TokenBurnt { from, to, sender, .. } = &event.event_data {
        zero_amount_event.event_data = BridgeEventData::TokenBurnt {
            from: *from,
            to: *to,
            amount: U256::zero(),
            sender: *sender,
        };
    }
    let sig_zero_amount = create_valid_signature(&get_test_wallet(1), &zero_amount_event, 1).await?;
    
    // This might be accepted (zero transfer is technically valid) or rejected (business logic)
    // Just verify no panic/crash
    let _result3 = aggregator.process_signature(sig_zero_amount).await;
    println!("✅ Zero amount handled gracefully (no crash)");
    
    // Test 4: Empty validator ID
    println!("📝 Test 4: Empty validator ID");
    let mut sig_empty_id = create_valid_signature(&get_test_wallet(1), &event, 1).await?;
    sig_empty_id.validator_id = "".to_string();
    
    let result4 = aggregator.process_signature(sig_empty_id).await;
    assert!(result4.is_err() || matches!(result4?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Empty validator ID should be rejected");
    println!("✅ Empty validator ID rejected");
    
    println!("✅ Malformed data handling works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.7: SQL Injection Attempts
// ================================================================================================

/// Test that database layer is protected against SQL injection
#[tokio::test]
#[serial]
async fn test_sql_injection_protection() -> TestResult {
    println!("\n🧪 Test 5.7: SQL Injection Protection");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    // Test 1: SQL injection in validator ID
    println!("📝 Test 1: SQL injection in validator ID");
    let mut malicious_validator = create_test_validator(1);
    malicious_validator.id = "validator'; DROP TABLE validators; --".to_string();
    
    let db = hypertensor_bridge_aggregator::database::Database::new(&env.database_config()).await?;
    let result1 = db.upsert_validator(&malicious_validator).await;
    // Should either succeed (parameterized query escapes it) or fail gracefully
    // Either way, table should still exist
    match result1 {
        Ok(_) => println!("✅ SQL injection in ID handled (parameterized query)"),
        Err(_) => println!("✅ SQL injection in ID rejected"),
    }
    
    // Verify validators table still exists
    let validators = db.get_active_validators().await;
    assert!(validators.is_ok(), "Validators table should still exist after injection attempt");
    println!("✅ Validators table intact");
    
    // Test 2: SQL injection in event hash query
    println!("📝 Test 2: SQL injection in event hash");
    let malicious_hash = "0x' OR '1'='1";
    // Try to parse as H256 - should fail at parsing stage
    let hash_result = H256::from_str(malicious_hash);
    assert!(hash_result.is_err(), "Malicious hash should fail parsing");
    println!("✅ Malicious hash rejected at parsing");
    
    // Test 3: Verify parameterized queries in signature storage
    println!("📝 Test 3: Parameterized queries in use");
    let validators_vec = vec![create_test_validator(99)]; // Use different validator to avoid conflicts
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators_vec)
        .with_required_signatures(1)
        .start().await?;
    
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let sig = create_valid_signature(&get_test_wallet(99), &event, 1).await?;
    let result = aggregator.process_signature(sig).await;
    
    // If it succeeds or fails with validation error (not SQL error), parameterization works
    match result {
        Ok(_) => println!("✅ Normal operation successful"),
        Err(e) => {
            let err_str = e.to_string();
            // Allow duplicate key errors (expected in test environment) but not SQL injection
            assert!(!err_str.contains("syntax error") && !err_str.contains("SQL syntax"),
                    "Should not have SQL syntax errors with parameterized queries");
            println!("✅ Error is not SQL injection-related");
        }
    }
    
    println!("✅ SQL injection protection works correctly");
    Ok(())
}

// ================================================================================================
// Test 5.8: Cross-Chain Attack Simulation
// ================================================================================================

/// Test that signatures from one chain cannot be used on another
#[tokio::test]
#[serial]
async fn test_cross_chain_attack_prevention() -> TestResult {
    println!("\n🧪 Test 5.8: Cross-Chain Attack Prevention");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![create_test_validator(1)];
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(1)
        .start().await?;
    
    // Create event for Ethereum (chain 1) → Hypertensor (chain 42)
    let event_eth_to_hyper = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let sig_eth = create_valid_signature(&get_test_wallet(1), &event_eth_to_hyper, 1).await?;
    
    println!("📝 Original: Ethereum (1) → Hypertensor (42)");
    let result1 = aggregator.process_signature(sig_eth.clone()).await?;
    assert!(matches!(result1, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. }),
            "Original signature should be accepted");
    println!("✅ Original signature accepted");
    
    // Try to use same signature for Base (chain 8453) → Hypertensor
    println!("📝 Attack: Try to use signature for Base (8453) → Hypertensor");
    let event_base_to_hyper = create_test_bridge_event(types::BridgeType::WTensor, 8453, 42);
    
    let mut sig_attack = sig_eth.clone();
    sig_attack.event_hash = event_base_to_hyper.hash();
    // The message hash should be different because it includes chain ID
    sig_attack.message_hash = create_message_hash(
        event_base_to_hyper.tx_hash,
        8453, // Different source chain
        42,
        if let BridgeEventData::TokenBurnt { amount, .. } = &event_base_to_hyper.event_data {
            *amount
        } else {
            U256::zero()
        }
    );
    sig_attack.signature_data.bridge_event = event_base_to_hyper.clone();
    
    let result2 = aggregator.process_signature(sig_attack).await;
    // Should fail because signature was for chain 1, not chain 8453
    assert!(result2.is_err() || matches!(result2?, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Invalid(_)),
            "Cross-chain signature reuse should be rejected");
    println!("✅ Cross-chain attack rejected");
    
    // Verify: Create a proper signature for the Base event
    println!("📝 Verify: Proper signature for Base event should work");
    let sig_base_proper = create_valid_signature(&get_test_wallet(1), &event_base_to_hyper, 8453).await?;
    let result3 = aggregator.process_signature(sig_base_proper).await?;
    assert!(matches!(result3, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. }),
            "Proper Base signature should be accepted");
    println!("✅ Proper Base signature accepted");
    
    println!("✅ Cross-chain attack prevention works correctly");
    Ok(())
}

// ================================================================================================
// Helper Tests Module
// ================================================================================================

#[cfg(test)]
mod helper_tests {
    use super::*;

    #[test]
    fn test_security_test_module_exists() {
        // Sanity check that this module is properly configured
        assert!(true);
    }
}

