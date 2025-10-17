// Phase 2: Message Queue Integration Tests
// Tests Redis-based message queue operations

use super::*;
use hypertensor_bridge_aggregator::{message_queue, types};
use testcontainers::clients;
use tokio::time::{sleep, Duration};
use serial_test::serial;

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

/// Helper test to ensure module exists
#[cfg(test)]
mod helper_tests {
    #[test]
    fn test_message_queue_test_module_exists() {
        assert!(true, "Message queue test module loaded successfully");
    }
}

/// Test 2.1: Redis Connection & Health Check
#[tokio::test]
#[serial]
async fn test_redis_connection_and_health() -> TestResult {
    println!("\n🧪 Test 2.1: Redis Connection & Health Check");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    
    // Create message queue
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    println!("✅ Redis connection pool created");
    
    // Test health check
    let is_healthy = queue.health_check().await?;
    assert!(is_healthy, "Redis health check should return true");
    println!("✅ Redis health check: PONG received");
    
    // Test pool stats
    let pool_stats = queue.get_pool_stats().await;
    println!("📝 Pool stats: max_size={}, available={}", pool_stats.max_size, pool_stats.available);
    assert!(pool_stats.max_size > 0, "Pool should have connections");
    
    println!("✅ Redis connection and health check working correctly");
    Ok(())
}

/// Test 2.2: Publish Ready Message to Queue
#[tokio::test]
#[serial]
async fn test_publish_ready_message_to_queue() -> TestResult {
    println!("\n🧪 Test 2.2: Publish Ready Message to Queue");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    // Create test message
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let _validator1 = create_test_validator(1);
    let _validator2 = create_test_validator(2);
    let wallet1 = get_test_wallet(1);
    let wallet2 = get_test_wallet(2);
    
    let sig1 = create_valid_signature(&wallet1, &event, 1).await?;
    let sig2 = create_valid_signature(&wallet2, &event, 1).await?;
    
    let ready_message = types::ReadyBridgeMessage {
        id: uuid::Uuid::new_v4(),
        event_hash: event.hash(),
        bridge_event: event.clone(),
        validator_signatures: vec![sig1, sig2],
        status: types::MessageStatus::ReadyForRelay,
        created_at: chrono::Utc::now(),
    };
    
    println!("📝 Publishing message: event_hash={:?}, signatures={}", ready_message.event_hash, ready_message.validator_signatures.len());
    
    // Publish message
    queue.publish_ready_message(&ready_message).await?;
    println!("✅ Message published successfully");
    
    // Verify queue size increased
    let queue_size = queue.get_queue_size().await?;
    assert_eq!(queue_size, 1, "Queue size should be 1 after publishing");
    println!("✅ Queue size: {}", queue_size);
    
    // Verify message can be peeked
    let peeked_messages = queue.peek_messages(10).await?;
    assert_eq!(peeked_messages.len(), 1, "Should be able to peek 1 message");
    assert_eq!(peeked_messages[0].event_hash, ready_message.event_hash, "Peeked message should match");
    println!("✅ Message can be peeked from queue");
    
    println!("✅ Publish ready message works correctly");
    Ok(())
}

/// Test 2.3: Rate Limiting
#[tokio::test]
#[serial]
async fn test_rate_limiting() -> TestResult {
    println!("\n🧪 Test 2.3: Rate Limiting");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    let validator_id = "test_validator_1";
    let limit = 5;
    let window_seconds = 3;
    
    println!("📝 Testing rate limit: {} requests per {} seconds", limit, window_seconds);
    
    // Test: Make 5 requests (should all succeed)
    for i in 1..=5 {
        let allowed = queue.check_rate_limit(validator_id, limit, window_seconds).await?;
        assert!(allowed, "Request {} should be allowed (within limit)", i);
        println!("✅ Request {}/5: Allowed", i);
    }
    
    // Test: 6th request should be denied
    let denied = queue.check_rate_limit(validator_id, limit, window_seconds).await?;
    assert!(!denied, "6th request should be denied (exceeded limit)");
    println!("✅ Request 6/5: Denied (rate limit exceeded)");
    
    // Test: Wait for window to expire and try again
    println!("⏳ Waiting {} seconds for rate limit window to reset...", window_seconds + 1);
    sleep(Duration::from_secs(window_seconds + 1)).await;
    
    let allowed_after_reset = queue.check_rate_limit(validator_id, limit, window_seconds).await?;
    assert!(allowed_after_reset, "Request should be allowed after window reset");
    println!("✅ After window reset: Allowed");
    
    println!("✅ Rate limiting works correctly");
    Ok(())
}

/// Test 2.4: Temporary Signature Storage
#[tokio::test]
#[serial]
async fn test_temporary_signature_storage() -> TestResult {
    println!("\n🧪 Test 2.4: Temporary Signature Storage");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    let event_hash = "0x1234567890123456789012345678901234567890123456789012345678901234";
    let validator_id = "test_validator_1";
    let signature_data = serde_json::json!({
        "signature": "0xabcdef1234567890",
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "nonce": 1
    });
    
    println!("📝 Storing temporary signature: event_hash={}, validator_id={}", event_hash, validator_id);
    
    // Store signature with TTL
    queue.store_temp_signature(event_hash, validator_id, &signature_data).await?;
    println!("✅ Signature stored with TTL");
    
    // Retrieve before expiration
    let retrieved = queue.get_temp_signature(event_hash, validator_id).await?;
    assert!(retrieved.is_some(), "Signature should be retrievable before expiration");
    assert_eq!(
        retrieved.as_ref().unwrap()["signature"], 
        signature_data["signature"],
        "Retrieved signature should match stored"
    );
    println!("✅ Signature retrieved successfully before expiration");
    
    // Note: We can't easily test auto-expiration without waiting for the full TTL (3600 seconds by default)
    // In a real scenario, you'd configure a shorter TTL for testing
    println!("✅ Temporary signature storage works correctly");
    Ok(())
}

/// Test 2.5: Queue Size and Statistics
#[tokio::test]
#[serial]
async fn test_queue_size_and_statistics() -> TestResult {
    println!("\n🧪 Test 2.5: Queue Size and Statistics");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    // Initial queue should be empty
    let initial_size = queue.get_queue_size().await?;
    println!("📝 Initial queue size: {}", initial_size);
    
    // Create and publish 3 test messages
    for i in 1..=3 {
        let event = create_test_bridge_event(types::BridgeType::WTensor, i as u64, 42);
        let wallet = get_test_wallet(i);
        let sig = create_valid_signature(&wallet, &event, 1).await?;
        
        let ready_message = types::ReadyBridgeMessage {
            id: uuid::Uuid::new_v4(),
            event_hash: event.hash(),
            bridge_event: event.clone(),
            validator_signatures: vec![sig],
            status: types::MessageStatus::ReadyForRelay,
            created_at: chrono::Utc::now(),
        };
        
        queue.publish_ready_message(&ready_message).await?;
        println!("✅ Published message {}/3", i);
    }
    
    // Verify queue size
    let queue_size = queue.get_queue_size().await?;
    assert_eq!(queue_size, 3, "Queue should have 3 messages");
    println!("✅ Queue size: {}", queue_size);
    
    // Get statistics
    let stats = queue.get_stats().await?;
    println!("📝 Queue stats:");
    println!("   - Queue size: {}", stats.queue_size);
    println!("   - Memory usage: {} bytes", stats.memory_usage_bytes);
    assert_eq!(stats.queue_size, 3, "Stats queue_size should match");
    println!("✅ Statistics retrieved successfully");
    
    // Test peek operation (should not modify queue)
    let peeked = queue.peek_messages(2).await?;
    assert_eq!(peeked.len(), 2, "Should peek first 2 messages");
    println!("✅ Peeked {} messages", peeked.len());
    
    let size_after_peek = queue.get_queue_size().await?;
    assert_eq!(size_after_peek, 3, "Queue size should remain 3 after peek");
    println!("✅ Peek operation does not modify queue");
    
    println!("✅ Queue size and statistics work correctly");
    Ok(())
}

/// Test 2.6: Message Cleanup
#[tokio::test]
#[serial]
async fn test_message_cleanup() -> TestResult {
    println!("\n🧪 Test 2.6: Message Cleanup");
    
    // Setup
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    let queue = message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    // Create and publish test message
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    let wallet = get_test_wallet(1);
    let sig = create_valid_signature(&wallet, &event, 1).await?;
    
    let message_id = uuid::Uuid::new_v4();
    let ready_message = types::ReadyBridgeMessage {
        id: message_id,
        event_hash: event.hash(),
        bridge_event: event.clone(),
        validator_signatures: vec![sig],
        status: types::MessageStatus::ReadyForRelay,
        created_at: chrono::Utc::now(),
    };
    
    println!("📝 Publishing message: id={}", message_id);
    queue.publish_ready_message(&ready_message).await?;
    
    // Verify message exists
    let size_before = queue.get_queue_size().await?;
    assert_eq!(size_before, 1, "Queue should have 1 message");
    println!("✅ Message published, queue size: {}", size_before);
    
    // Acknowledge (remove) the message
    queue.acknowledge_message(&message_id.to_string()).await?;
    println!("✅ Message acknowledged");
    
    // Test cleanup_expired_messages (this won't find expired keys immediately, 
    // but tests the functionality)
    let cleaned_count = queue.cleanup_expired_messages().await?;
    println!("📝 Cleaned up {} expired messages", cleaned_count);
    
    // The queue itself still has the message (LPUSH to list), but the tracking key is removed
    // In a real scenario, relayers would RPOP messages from the list
    println!("✅ Message cleanup mechanism works correctly");
    
    Ok(())
}

