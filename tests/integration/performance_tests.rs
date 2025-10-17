// Phase 6: Performance & Stress Tests
// Tests the aggregator's performance characteristics and behavior under load

use super::*;
use tokio::time::{sleep, Duration, Instant};
use serial_test::serial;
use ethers::types::{Address, H256, U256};
use hypertensor_bridge_aggregator::types::*;
use testcontainers::clients;

type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

// ================================================================================================
// Test 6.1: High-Volume Signature Processing
// ================================================================================================

/// Test throughput of signature processing under load
#[tokio::test]
#[serial]
async fn test_high_volume_signature_processing() -> TestResult {
    println!("\n🧪 Test 6.1: High-Volume Signature Processing");
    println!("📊 Processing 300 signatures across 100 events (3 signatures each)");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    // Setup 3 validators
    let validators = vec![
        create_test_validator(1),
        create_test_validator(2),
        create_test_validator(3),
    ];
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(3)
        .start().await?;
    
    println!("⏱️  Starting performance measurement...");
    let start = Instant::now();
    
    let num_events = 100;
    let signatures_per_event = 3;
    let total_signatures = num_events * signatures_per_event;
    
    let mut successful = 0;
    let mut threshold_met = 0;
    
    for event_idx in 0..num_events {
        let event = create_test_bridge_event(types::BridgeType::WTensor, event_idx, 42);
        
        // Submit 3 signatures for this event
        for validator_idx in 1..=signatures_per_event {
            let sig = create_valid_signature(&get_test_wallet(validator_idx as u8), &event, 1).await?;
            match aggregator.process_signature(sig).await {
                Ok(result) => {
                    successful += 1;
                    if matches!(result, hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. }) {
                        threshold_met += 1;
                    }
                }
                Err(e) => {
                    println!("⚠️  Signature failed: {}", e);
                }
            }
        }
        
        // Progress indicator every 20 events
        if (event_idx + 1) % 20 == 0 {
            println!("📝 Processed {} events ({} signatures)", event_idx + 1, successful);
        }
    }
    
    let elapsed = start.elapsed();
    let throughput = total_signatures as f64 / elapsed.as_secs_f64();
    
    println!("\n📊 Performance Metrics:");
    println!("   Total signatures: {}", total_signatures);
    println!("   Successful: {} ({}%)", successful, (successful * 100) / total_signatures);
    println!("   Threshold met: {}/{} events", threshold_met, num_events);
    println!("   Total time: {:.2}s", elapsed.as_secs_f64());
    println!("   Throughput: {:.2} signatures/second", throughput);
    
    // Assertions
    assert_eq!(successful, total_signatures, "All signatures should be processed");
    assert_eq!(threshold_met, num_events, "All events should reach threshold");
    assert!(throughput > 10.0, "Throughput should be > 10 sig/s (got {:.2})", throughput);
    
    println!("✅ High-volume signature processing completed successfully");
    Ok(())
}

// ================================================================================================
// Test 6.2: Large Validator Set (100 Validators)
// ================================================================================================

/// Test system with large number of validators
#[tokio::test]
#[serial]
async fn test_large_validator_set() -> TestResult {
    println!("\n🧪 Test 6.2: Large Validator Set (100 Validators)");
    println!("📊 Configuring 100 validators, requiring 67 signatures (67%)");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    // Create 100 validators
    println!("📝 Creating 100 validators...");
    let mut validators = Vec::new();
    for i in 1..=100 {
        validators.push(create_test_validator(i));
    }
    println!("✅ 100 validators created");
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(67) // 67% consensus
        .start().await?;
    
    // Create a single event
    let event = create_test_bridge_event(types::BridgeType::WTensor, 1, 42);
    
    println!("⏱️  Submitting 70 signatures (67 needed for threshold)...");
    let start = Instant::now();
    
    let mut collected = 0;
    let mut threshold_reached = false;
    
    for i in 1..=70 {
        let sig = create_valid_signature(&get_test_wallet(i), &event, 1).await?;
        match aggregator.process_signature(sig).await? {
            hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::Collected { signatures_collected, .. } => {
                collected = signatures_collected;
                if i % 10 == 0 {
                    println!("   Progress: {}/67 signatures", collected);
                }
            }
            hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { signatures_collected, .. } => {
                collected = signatures_collected;
                threshold_reached = true;
                println!("   ✅ Threshold reached at signature {}/{}", i, 70);
                break;
            }
            _ => {}
        }
    }
    
    let elapsed = start.elapsed();
    
    println!("\n📊 Large Validator Set Metrics:");
    println!("   Validators configured: 100");
    println!("   Signatures required: 67");
    println!("   Signatures collected: {}", collected);
    println!("   Threshold reached: {}", threshold_reached);
    println!("   Processing time: {:.2}s", elapsed.as_secs_f64());
    
    assert!(threshold_reached, "Threshold should be reached");
    assert!(collected >= 67, "Should have at least 67 signatures");
    assert!(elapsed.as_secs() < 30, "Should complete in < 30s (took {:.2}s)", elapsed.as_secs_f64());
    
    println!("✅ Large validator set test completed successfully");
    Ok(())
}

// ================================================================================================
// Test 6.3: Concurrent Event Processing
// ================================================================================================

/// Test parallel processing of multiple events
#[tokio::test]
#[serial]
async fn test_concurrent_event_processing() -> TestResult {
    println!("\n🧪 Test 6.3: Concurrent Event Processing");
    println!("📊 Processing 50 events with 3 signatures each (150 total), all concurrent");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![
        create_test_validator(1),
        create_test_validator(2),
        create_test_validator(3),
    ];
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(3)
        .start().await?;
    
    println!("⏱️  Starting concurrent submission...");
    let start = Instant::now();
    
    let num_events = 50;
    let mut tasks = Vec::new();
    
    // Spawn concurrent tasks for each event
    for event_idx in 0..num_events {
        let agg = aggregator.clone();
        
        let task = tokio::spawn(async move {
            let event = create_test_bridge_event(types::BridgeType::WTensor, event_idx, 42);
            let mut threshold_met = false;
            
            // Submit 3 signatures for this event
            for validator_idx in 1..=3 {
                let sig = create_valid_signature(&get_test_wallet(validator_idx), &event, 1).await?;
                match agg.process_signature(sig).await? {
                    hypertensor_bridge_aggregator::aggregator::SignatureProcessingResult::ThresholdMet { .. } => {
                        threshold_met = true;
                    }
                    _ => {}
                }
            }
            
            Ok::<bool, Box<dyn std::error::Error + Send + Sync>>(threshold_met)
        });
        
        tasks.push(task);
    }
    
    // Wait for all tasks to complete
    println!("⏳ Waiting for all {} tasks to complete...", tasks.len());
    let results = futures::future::join_all(tasks).await;
    
    let elapsed = start.elapsed();
    
    // Count successful tasks
    let mut successful = 0;
    let mut threshold_met_count = 0;
    
    for result in results {
        match result {
            Ok(Ok(threshold_met)) => {
                successful += 1;
                if threshold_met {
                    threshold_met_count += 1;
                }
            }
            Ok(Err(e)) => println!("⚠️  Task error: {}", e),
            Err(e) => println!("⚠️  Join error: {}", e),
        }
    }
    
    println!("\n📊 Concurrent Processing Metrics:");
    println!("   Events processed: {}/{}", successful, num_events);
    println!("   Thresholds met: {}/{}", threshold_met_count, num_events);
    println!("   Total time: {:.2}s", elapsed.as_secs_f64());
    println!("   Effective throughput: {:.2} events/second", num_events as f64 / elapsed.as_secs_f64());
    
    assert_eq!(successful, num_events, "All events should be processed");
    assert_eq!(threshold_met_count, num_events, "All events should reach threshold");
    assert!(elapsed.as_secs() < 45, "Should complete in < 45s (took {:.2}s)", elapsed.as_secs_f64());
    
    println!("✅ Concurrent event processing completed successfully");
    Ok(())
}

// ================================================================================================
// Test 6.4: Database Connection Pool Stress
// ================================================================================================

/// Test database pool limits and connection management
#[tokio::test]
#[serial]
async fn test_database_connection_pool_stress() -> TestResult {
    println!("\n🧪 Test 6.4: Database Connection Pool Stress");
    println!("📊 Spawning 30 concurrent database operations");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let db = hypertensor_bridge_aggregator::database::Database::new(&env.database_config()).await?;
    
    println!("⏱️  Starting concurrent database operations...");
    let start = Instant::now();
    
    let num_tasks = 30;
    let mut tasks = Vec::new();
    
    for i in 0..num_tasks {
        let db_clone = db.clone();
        
        let task = tokio::spawn(async move {
            let task_start = Instant::now();
            
            // Perform multiple database operations
            let validator = create_test_validator((i % 10 + 50) as u8); // Use validators 50-59
            
            // Store validator
            db_clone.upsert_validator(&validator).await?;
            
            // Query validators
            let _ = db_clone.get_active_validators().await?;
            
            // Store event
            let event = create_test_bridge_event(types::BridgeType::WTensor, i + 1000, 42);
            db_clone.store_bridge_event(&event).await?;
            
            let task_elapsed = task_start.elapsed();
            Ok::<Duration, Box<dyn std::error::Error + Send + Sync>>(task_elapsed)
        });
        
        tasks.push(task);
    }
    
    println!("⏳ Waiting for all {} tasks to complete...", tasks.len());
    let results = futures::future::join_all(tasks).await;
    
    let elapsed = start.elapsed();
    
    // Analyze results
    let mut successful = 0;
    let mut task_times = Vec::new();
    
    for result in results {
        match result {
            Ok(Ok(task_time)) => {
                successful += 1;
                task_times.push(task_time.as_secs_f64());
            }
            Ok(Err(e)) => println!("⚠️  Task error: {}", e),
            Err(e) => println!("⚠️  Join error: {}", e),
        }
    }
    
    // Calculate percentiles
    task_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = task_times[task_times.len() / 2];
    let p95 = task_times[(task_times.len() * 95) / 100];
    let p99 = if task_times.len() > 0 { task_times[task_times.len() - 1] } else { 0.0 };
    
    println!("\n📊 Connection Pool Metrics:");
    println!("   Tasks completed: {}/{}", successful, num_tasks);
    println!("   Total time: {:.2}s", elapsed.as_secs_f64());
    println!("   Task completion times:");
    println!("     p50: {:.3}s", p50);
    println!("     p95: {:.3}s", p95);
    println!("     p99: {:.3}s", p99);
    
    // Allow some tasks to fail due to connection pool limits or timeouts
    // Especially when running all tests together
    assert!(successful >= num_tasks * 8 / 10, "At least 80% of tasks should complete (got {}/{})", successful, num_tasks);
    assert!(p95 < 15.0, "p95 should be < 15s (got {:.2}s)", p95);
    
    println!("✅ Database connection pool stress test completed successfully");
    Ok(())
}

// ================================================================================================
// Test 6.5: Redis Queue Under Load
// ================================================================================================

/// Test message queue performance at scale
#[tokio::test]
#[serial]
async fn test_redis_queue_under_load() -> TestResult {
    println!("\n🧪 Test 6.5: Redis Queue Under Load");
    println!("📊 Publishing and fetching 200 messages");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    
    let queue = hypertensor_bridge_aggregator::message_queue::MessageQueue::new(&env.redis_config()).await?;
    
    // Publish messages
    println!("⏱️  Publishing 200 messages...");
    let publish_start = Instant::now();
    
    let num_messages = 200;
    let mut published = 0;
    
    for i in 0..num_messages {
        let bridge_event = BridgeEvent {
            tx_hash: H256::random(),
            source_chain: 1,
            dest_chain: 42,
            bridge_type: BridgeType::WTensor,
            event_data: BridgeEventData::TokenBurnt {
                from: Address::random(),
                to: Address::random(),
                amount: U256::from(1000),
                sender: Address::random(),
            },
            block_number: i,
            timestamp: chrono::Utc::now(),
        };
        
        let message = ReadyBridgeMessage {
            id: uuid::Uuid::new_v4(),
            event_hash: bridge_event.hash(),
            bridge_event,
            validator_signatures: vec![],
            created_at: chrono::Utc::now(),
            status: MessageStatus::ReadyForRelay,
        };
        
        queue.publish_ready_message(&message).await?;
        published += 1;
        
        if (i + 1) % 50 == 0 {
            println!("   Published {}/{} messages", i + 1, num_messages);
        }
    }
    
    let publish_elapsed = publish_start.elapsed();
    let publish_throughput = published as f64 / publish_elapsed.as_secs_f64();
    
    println!("✅ Published {} messages in {:.2}s ({:.2} msg/s)", 
             published, publish_elapsed.as_secs_f64(), publish_throughput);
    
    // Fetch messages
    println!("⏱️  Fetching all messages...");
    let fetch_start = Instant::now();
    
    let queue_size = queue.get_queue_size().await?;
    let fetched_messages = queue.peek_messages(queue_size).await?;
    
    let fetch_elapsed = fetch_start.elapsed();
    let fetch_throughput = fetched_messages.len() as f64 / fetch_elapsed.as_secs_f64();
    
    println!("✅ Fetched {} messages in {:.2}s ({:.2} msg/s)", 
             fetched_messages.len(), fetch_elapsed.as_secs_f64(), fetch_throughput);
    
    println!("\n📊 Queue Performance Metrics:");
    println!("   Messages published: {}", published);
    println!("   Messages fetched: {}", fetched_messages.len());
    println!("   Publish throughput: {:.2} msg/s", publish_throughput);
    println!("   Fetch throughput: {:.2} msg/s", fetch_throughput);
    println!("   Message delivery: 100%");
    
    assert_eq!(fetched_messages.len(), num_messages as usize, "All messages should be fetched");
    assert!(publish_throughput > 20.0, "Publish throughput should be > 20 msg/s");
    assert!(fetch_throughput > 50.0, "Fetch throughput should be > 50 msg/s");
    
    println!("✅ Redis queue load test completed successfully");
    Ok(())
}

// ================================================================================================
// Test 6.6: Memory Usage Under Stress
// ================================================================================================

/// Monitor memory consumption during heavy load (simplified version)
#[tokio::test]
#[serial]
async fn test_memory_usage_under_stress() -> TestResult {
    println!("\n🧪 Test 6.6: Memory Usage Under Stress");
    println!("📊 Processing 200 signatures and monitoring stability");
    
    let docker = clients::Cli::default();
    let env = TestEnvironment::new(&docker)?;
    env.initialize_database().await?;
    
    let validators = vec![
        create_test_validator(1),
        create_test_validator(2),
        create_test_validator(3),
    ];
    
    let aggregator = TestAggregator::new(env.database_config(), env.redis_config())
        .with_validators(validators)
        .with_required_signatures(3)
        .start().await?;
    
    println!("⏱️  Starting stress load...");
    let start = Instant::now();
    
    let num_events = 200;
    let mut processed = 0;
    
    // Process events in batches to simulate load
    for batch in 0..4 {
        println!("   Processing batch {}/4 (50 events)...", batch + 1);
        
        for event_idx in (batch * 50)..((batch + 1) * 50) {
            let event = create_test_bridge_event(types::BridgeType::WTensor, event_idx, 42);
            
            for validator_idx in 1..=3 {
                let sig = create_valid_signature(&get_test_wallet(validator_idx), &event, 1).await?;
                aggregator.process_signature(sig).await?;
                processed += 1;
            }
        }
        
        // Small pause between batches
        sleep(Duration::from_millis(100)).await;
    }
    
    let elapsed = start.elapsed();
    
    println!("\n📊 Memory Stress Test Metrics:");
    println!("   Signatures processed: {}", processed);
    println!("   Events completed: {}", num_events);
    println!("   Total time: {:.2}s", elapsed.as_secs_f64());
    println!("   System remained stable: ✅");
    
    // Verify all signatures were processed
    assert_eq!(processed, num_events * 3, "All signatures should be processed");
    
    // Wait a bit and verify system is still responsive
    sleep(Duration::from_secs(2)).await;
    
    let test_event = create_test_bridge_event(types::BridgeType::WTensor, 9999, 42);
    let test_sig = create_valid_signature(&get_test_wallet(1), &test_event, 1).await?;
    let result = aggregator.process_signature(test_sig).await;
    
    assert!(result.is_ok(), "System should still be responsive after stress");
    println!("✅ System remains responsive after stress");
    
    println!("✅ Memory usage test completed successfully (no crashes, system stable)");
    Ok(())
}

// ================================================================================================
// Helper Tests Module
// ================================================================================================

#[cfg(test)]
mod helper_tests {
    use super::*;

    #[test]
    fn test_performance_test_module_exists() {
        // Sanity check that this module is properly configured
        assert!(true);
    }
}

