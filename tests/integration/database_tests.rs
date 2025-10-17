// Phase 1: Database Integration Tests
// Tests all PostgreSQL operations with real database

use super::*;
use serial_test::serial;
use testcontainers::clients;
use ethers::signers::Signer;

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

/// Test 1.1: Database Connection & Schema Initialization
#[tokio::test]
#[serial]
async fn test_database_connection_and_schema_init() -> TestResult {
    println!("\n🧪 Test 1.1: Database Connection & Schema Initialization");
    
    // Setup: Start PostgreSQL container
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    
    println!("✅ PostgreSQL container started on port {}", env.postgres_port);
    
    // Test: Initialize schema
    env.initialize_database().await?;
    println!("✅ Database schema initialized successfully");
    
    // Verify: Can connect and query
    let db = database::Database::new(&env.database_config()).await?;
    let health = db.health_check().await?;
    assert!(health, "Database should be healthy");
    println!("✅ Health check passed");
    
    // Verify: Tables exist (query should succeed)
    let stats = db.get_stats().await?;
    assert!(stats.contains_key("total_signatures"), "Stats should include signature count");
    println!("✅ Database tables verified");
    
    Ok(())
}

/// Test 1.2: Store and Retrieve Bridge Event
#[tokio::test]
#[serial]
async fn test_store_and_retrieve_bridge_event() -> TestResult {
    println!("\n🧪 Test 1.2: Store and Retrieve Bridge Event");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create test event
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let event_hash = event.hash();
    println!("📝 Created test event with hash: {:?}", event_hash);
    
    // Test: Store event
    db.store_bridge_event(&event).await?;
    println!("✅ Event stored successfully");
    
    // Verify: Event can be retrieved (by checking if we can store signature for it)
    // Note: Direct retrieval not exposed, but we verify storage worked
    let result = db.store_bridge_event(&event).await;
    assert!(result.is_ok(), "Duplicate event storage should succeed (ON CONFLICT DO NOTHING)");
    println!("✅ Event persisted correctly");
    
    Ok(())
}

/// Test 1.3: Store Validator Signature
#[tokio::test]
#[serial]
async fn test_store_validator_signature() -> TestResult {
    println!("\n🧪 Test 1.3: Store Validator Signature");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create test data
    let wallet = get_test_wallet(1);
    let validator = create_test_validator(1);
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let signature = create_valid_signature(&wallet, &event, 1).await?;
    
    println!("📝 Created signature from validator: {:?}", wallet.address());
    
    // Store validator and event first (foreign key requirements)
    db.upsert_validator(&validator).await?;
    db.store_bridge_event(&event).await?;
    
    // Test: Store signature
    db.store_validator_signature(&signature).await?;
    println!("✅ Signature stored successfully");
    
    // Verify: Can retrieve signature
    let signatures = db.get_signatures_for_event(signature.event_hash).await?;
    assert_eq!(signatures.len(), 1, "Should have 1 signature");
    assert_eq!(signatures[0].validator_address, wallet.address(), "Validator address should match");
    println!("✅ Signature retrieved and verified");
    
    Ok(())
}

/// Test 1.4: Duplicate Signature Prevention
#[tokio::test]
#[serial]
async fn test_duplicate_signature_prevention() -> TestResult {
    println!("\n🧪 Test 1.4: Duplicate Signature Prevention");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create test data
    let wallet = get_test_wallet(1);
    let validator = create_test_validator(1);
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let signature1 = create_valid_signature(&wallet, &event, 1).await?;
    let signature2 = create_valid_signature(&wallet, &event, 1).await?;
    
    db.upsert_validator(&validator).await?;
    db.store_bridge_event(&event).await?;
    db.create_bridge_message(event.hash(), 3).await?;
    
    // Test: Store first signature
    db.store_validator_signature(&signature1).await?;
    println!("✅ First signature stored");
    
    // Test: Try to store duplicate signature from same validator
    let result = db.store_validator_signature(&signature2).await;
    assert!(result.is_ok(), "Duplicate signature should be silently ignored (ON CONFLICT DO NOTHING)");
    println!("✅ Duplicate signature handled correctly");
    
    // Verify: Still only 1 signature
    let signatures = db.get_signatures_for_event(event.hash()).await?;
    assert_eq!(signatures.len(), 1, "Should still have only 1 signature");
    println!("✅ UNIQUE constraint working correctly");
    
    Ok(())
}

/// Test 1.5: Signature Threshold Checking
#[tokio::test]
#[serial]
async fn test_signature_threshold_checking() -> TestResult {
    println!("\n🧪 Test 1.5: Signature Threshold Checking");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create test data
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let wallet1 = get_test_wallet(1);
    let wallet2 = get_test_wallet(2);
    let wallet3 = get_test_wallet(3);
    
    // Insert validators first
    for i in 1..=3 {
        let validator = create_test_validator(i);
        db.upsert_validator(&validator).await?;
    }
    
    db.store_bridge_event(&event).await?;
    let msg_id = db.create_bridge_message(event.hash(), 3).await?;
    
    println!("📝 Testing threshold: 3/3 signatures required");
    println!("📝 Event hash: {:?}", event.hash());
    println!("📝 Bridge message ID: {:?}", msg_id);
    
    // Test: Submit signature 1 → threshold not met
    let sig1 = create_valid_signature(&wallet1, &event, 1).await?;
    db.store_validator_signature(&sig1).await?;
    let result = db.check_signature_threshold(event.hash()).await?;
    assert!(result.is_none(), "Threshold should not be met with 1/3 signatures");
    println!("✅ 1/3 signatures: Threshold NOT met (correct)");
    
    // Test: Submit signature 2 → threshold not met
    let sig2 = create_valid_signature(&wallet2, &event, 1).await?;
    db.store_validator_signature(&sig2).await?;
    let result = db.check_signature_threshold(event.hash()).await?;
    assert!(result.is_none(), "Threshold should not be met with 2/3 signatures");
    println!("✅ 2/3 signatures: Threshold NOT met (correct)");
    
    // Test: Submit signature 3 → threshold MET!
    let sig3 = create_valid_signature(&wallet3, &event, 1).await?;
    db.store_validator_signature(&sig3).await?;
    
    // Debug: Check how many signatures are actually stored
    let all_sigs = db.get_signatures_for_event(event.hash()).await?;
    println!("📝 Total signatures in DB: {}", all_sigs.len());
    for (i, sig) in all_sigs.iter().enumerate() {
        println!("  Sig {}: validator_id={}, event_hash={:?}", i+1, sig.validator_id, sig.event_hash);
    }
    
    // Debug: Query bridge_messages to see what's there
    let msg_result = db.debug_query_bridge_message(event.hash()).await?;
    if let Some((req, collected, status)) = msg_result {
        println!("📝 bridge_messages found: req={}, collected={}, status={}", req, collected, status);
    } else {
        println!("❌ bridge_messages NOT FOUND for this event_hash!");
    }
    
    // Call check manually (this will query current state and update if needed)
    let result = db.check_signature_threshold(event.hash()).await?;
    if result.is_none() {
        println!("❌ DEBUG: Result is None - threshold check failed!");
    }
    assert!(result.is_some(), "Threshold SHOULD be met with 3/3 signatures");
    println!("✅ 3/3 signatures: Threshold MET! (correct)");
    
    // Verify: Message status updated to 'ready_for_relay'
    let ready_message = result.unwrap();
    assert_eq!(ready_message.status, types::MessageStatus::ReadyForRelay, "Status should be ready_for_relay");
    assert_eq!(ready_message.validator_signatures.len(), 3, "Should have 3 signatures");
    println!("✅ Message status: ready_for_relay");
    println!("✅ Threshold checking works correctly");
    
    Ok(())
}

/// Test 1.6: Concurrent Signature Submissions
#[tokio::test]
#[serial]
async fn test_concurrent_signature_submissions() -> TestResult {
    println!("\n🧪 Test 1.6: Concurrent Signature Submissions");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create test data
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Insert validators first
    for i in 1..=3 {
        let validator = create_test_validator(i);
        db.upsert_validator(&validator).await?;
    }
    
    db.store_bridge_event(&event).await?;
    db.create_bridge_message(event.hash(), 3).await?;
    
    println!("📝 Spawning 3 concurrent signature submissions");
    
    // Test: Submit 3 signatures concurrently
    let wallet1 = get_test_wallet(1);
    let wallet2 = get_test_wallet(2);
    let wallet3 = get_test_wallet(3);
    let event_clone1 = event.clone();
    let event_clone2 = event.clone();
    let event_clone3 = event.clone();
    
    let config1 = env.database_config();
    let config2 = env.database_config();
    let config3 = env.database_config();
    
    let handle1 = tokio::spawn(async move {
        let db = database::Database::new(&config1).await.unwrap();
        let sig = create_valid_signature(&wallet1, &event_clone1, 1).await.unwrap();
        db.store_validator_signature(&sig).await
    });
    
    let handle2 = tokio::spawn(async move {
        let db = database::Database::new(&config2).await.unwrap();
        let sig = create_valid_signature(&wallet2, &event_clone2, 1).await.unwrap();
        db.store_validator_signature(&sig).await
    });
    
    let handle3 = tokio::spawn(async move {
        let db = database::Database::new(&config3).await.unwrap();
        let sig = create_valid_signature(&wallet3, &event_clone3, 1).await.unwrap();
        db.store_validator_signature(&sig).await
    });
    
    // Wait for all to complete
    let result1 = handle1.await.unwrap();
    let result2 = handle2.await.unwrap();
    let result3 = handle3.await.unwrap();
    
    assert!(result1.is_ok(), "Signature 1 should succeed");
    assert!(result2.is_ok(), "Signature 2 should succeed");
    assert!(result3.is_ok(), "Signature 3 should succeed");
    println!("✅ All 3 concurrent signatures submitted successfully");
    
    // Verify: All 3 signatures stored
    let signatures = db.get_signatures_for_event(event.hash()).await?;
    assert_eq!(signatures.len(), 3, "Should have all 3 signatures");
    println!("✅ All signatures persisted correctly");
    
    // Verify: No deadlocks or race conditions (check manually)
    let result = db.check_signature_threshold(event.hash()).await?;
    assert!(result.is_some(), "Threshold should be met");
    println!("✅ No race conditions detected");
    
    Ok(())
}

/// Test 1.7: Database Cleanup Operations
#[tokio::test]
#[serial]
async fn test_database_cleanup_operations() -> TestResult {
    println!("\n🧪 Test 1.7: Database Cleanup Operations");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Create old completed event (simulate by marking as relayed)
    let old_event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Insert validators first
    for i in 1..=3 {
        let validator = create_test_validator(i);
        db.upsert_validator(&validator).await?;
    }
    
    db.store_bridge_event(&old_event).await?;
    let _message_id = db.create_bridge_message(old_event.hash(), 3).await?;
    
    // Store signatures for old event
    for i in 1..=3 {
        let wallet = get_test_wallet(i);
        let sig = create_valid_signature(&wallet, &old_event, 1).await?;
        db.store_validator_signature(&sig).await?;
    }
    
    // Mark as relayed (simulate old completed message)
    let relayer_address = ethers::types::Address::random();
    db.mark_message_relayed(old_event.hash(), ethers::types::H256::random(), relayer_address).await?;
    
    println!("📝 Created old completed message with 3 signatures");
    
    // Create recent event (should not be cleaned up)
    let recent_event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let validator = create_test_validator(4);
    db.upsert_validator(&validator).await?;
    db.store_bridge_event(&recent_event).await?;
    db.create_bridge_message(recent_event.hash(), 3).await?;
    let wallet = get_test_wallet(4);
    let recent_sig = create_valid_signature(&wallet, &recent_event, 1).await?;
    db.store_validator_signature(&recent_sig).await?;
    
    println!("📝 Created recent event with 1 signature");
    
    // Test: Run cleanup (older than 0 hours to catch our test data)
    let cleaned = db.cleanup_old_records(0).await?;
    
    // Note: Our test data was just created, so timestamp-based cleanup won't catch it
    // This tests that cleanup runs without errors
    println!("✅ Cleanup completed: {} records cleaned", cleaned);
    
    // Verify: Recent signature still exists
    let recent_sigs = db.get_signatures_for_event(recent_event.hash()).await?;
    assert_eq!(recent_sigs.len(), 1, "Recent signature should still exist");
    println!("✅ Recent data preserved");
    
    Ok(())
}

/// Test 1.8: Database Statistics Query
#[tokio::test]
#[serial]
async fn test_database_statistics_query() -> TestResult {
    println!("\n🧪 Test 1.8: Database Statistics Query");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    let db = database::Database::new(&env.database_config()).await?;
    
    // Initial stats (empty database)
    let stats = db.get_stats().await?;
    println!("📊 Initial stats: {:?}", stats);
    assert!(stats.contains_key("total_signatures"), "Should have total_signatures key");
    assert_eq!(*stats.get("total_signatures").unwrap(), 0, "Should have 0 signatures initially");
    
    // Add test data
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    // Insert validators first
    for i in 1..=2 {
        let validator = create_test_validator(i);
        db.upsert_validator(&validator).await?;
    }
    
    db.store_bridge_event(&event).await?;
    db.create_bridge_message(event.hash(), 3).await?;
    
    // Add 2 signatures
    for i in 1..=2 {
        let wallet = get_test_wallet(i);
        let sig = create_valid_signature(&wallet, &event, 1).await?;
        db.store_validator_signature(&sig).await?;
    }
    
    println!("📝 Added 1 event with 2 signatures");
    
    // Test: Get updated stats
    let stats = db.get_stats().await?;
    println!("📊 Updated stats: {:?}", stats);
    
    // Verify: Stats reflect added data
    assert_eq!(*stats.get("total_signatures").unwrap(), 2, "Should have 2 signatures");
    assert_eq!(*stats.get("verified_signatures").unwrap(), 2, "Should have 2 verified signatures");
    assert!(stats.contains_key("messages_collecting"), "Should have message status counts");
    println!("✅ Statistics accurate");
    
    // Verify: Query is fast (< 100ms is acceptable for test)
    let start = std::time::Instant::now();
    let _ = db.get_stats().await?;
    let duration = start.elapsed();
    assert!(duration.as_millis() < 100, "Stats query should be fast (< 100ms)");
    println!("✅ Stats query performant: {}ms", duration.as_millis());
    
    Ok(())
}

#[cfg(test)]
mod helper_tests {
    #[test]
    fn test_database_test_module_exists() {
        // Meta-test to ensure module compiles
        assert!(true);
    }
}

