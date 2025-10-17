# Aggregator Integration Test Plan

## Overview

This document outlines the comprehensive integration test strategy for the **Hypertensor Bridge Aggregator** component. The aggregator is the central coordinator that collects validator signatures, verifies them, enforces threshold consensus, and queues messages for relayers.

**Test Goal**: Verify that the aggregator correctly handles all real-world scenarios including database operations, message queuing, signature verification, security attacks, performance under load, and failure recovery.

---

## System Architecture Context

```
┌─────────────┐         ┌──────────────┐         ┌─────────────┐
│  Validators │────────>│  Aggregator  │────────>│  Relayers   │
│  (3 nodes)  │  HTTP   │  (Core SUT)  │  Redis  │  (3 nodes)  │
└─────────────┘  POST   └──────────────┘  Queue  └─────────────┘
                           │         │
                           │         │
                   ┌───────┘         └──────┐
                   │                        │
             PostgreSQL                  Redis
            (signatures,              (message queue,
             messages,                 rate limiting,
             validators)               temp storage)
```

### Key Components Under Test

1. **Database (`database.rs`)**
   - PostgreSQL connection pool
   - Signature storage & retrieval
   - Event tracking
   - Threshold checking
   - Stats & cleanup

2. **Message Queue (`message_queue.rs`)**
   - Redis connection pool
   - Message publishing
   - Rate limiting
   - TTL management
   - Queue statistics

3. **Signature Verifier (`signature_verifier.rs`)**
   - ECDSA signature verification
   - Validator authorization
   - Message timing validation
   - Batch verification

4. **Aggregator Core (`aggregator.rs`)**
   - Signature collection
   - Threshold consensus
   - State management
   - Metrics tracking

---

## Test Strategy

### Philosophy

1. **Real Infrastructure**: Use actual PostgreSQL and Redis (via testcontainers)
2. **Isolated Tests**: Each test creates its own database schema and Redis namespace
3. **Comprehensive Coverage**: Test happy paths, edge cases, errors, and attacks
4. **Deterministic**: All tests should be reproducible and fast
5. **Serial Execution**: Use `#[serial]` to prevent resource contention

### Test Categories

| Category | Focus | Test Count | Priority |
|----------|-------|------------|----------|
| Phase 1: Database Integration | PostgreSQL operations | 8 | Critical |
| Phase 2: Message Queue Integration | Redis operations | 6 | Critical |
| Phase 3: Signature Verification | Crypto & validation | 8 | Critical |
| Phase 4: Threshold Consensus | State machine logic | 7 | Critical |
| Phase 5: Security & Attacks | DoS, replay, malicious | 8 | High |
| Phase 6: Performance & Stress | Load, concurrency | 6 | High |
| Phase 7: Failure & Recovery | Resilience, cleanup | 8 | High |
| **Total** | | **51** | |

---

## Test Infrastructure Setup

### Dependencies Required

```toml
[dev-dependencies]
tokio-test = "0.4"
testcontainers = "0.15"
serial_test = "3.0"
tempfile = "3.8"
```

### Test Utilities Structure

```
aggregator/
└── tests/
    ├── integration/
    │   ├── mod.rs                          # Test root
    │   ├── database_tests.rs               # Phase 1
    │   ├── message_queue_tests.rs          # Phase 2
    │   ├── signature_verification_tests.rs # Phase 3
    │   ├── threshold_consensus_tests.rs    # Phase 4
    │   ├── security_tests.rs               # Phase 5
    │   ├── performance_tests.rs            # Phase 6
    │   └── failure_recovery_tests.rs       # Phase 7
    └── utils/
        ├── mod.rs
        ├── test_containers.rs      # PostgreSQL & Redis setup
        ├── test_data_factory.rs    # Create test signatures, events
        ├── test_aggregator.rs      # Helper to create test aggregator
        └── assertions.rs           # Custom assertions
```

---

## Phase 1: Database Integration Tests (8 Tests)

**Objective**: Verify all PostgreSQL operations work correctly with real database

### Test Cases

#### 1.1 Test Database Connection & Schema Initialization ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_connection_and_schema_init()
```
**What it tests:**
- Testcontainer PostgreSQL startup
- Database connection pool creation
- Schema migration execution
- Health check queries

**Success criteria:**
- Database starts within 10 seconds
- All tables created successfully
- Connection pool has available connections

---

#### 1.2 Test Store and Retrieve Bridge Event ✅
```rust
#[tokio::test]
#[serial]
async fn test_store_and_retrieve_bridge_event()
```
**What it tests:**
- Insert bridge event into `bridge_events` table
- Retrieve event by hash
- Verify all fields match (tx_hash, chains, event_data)

**Success criteria:**
- Event stored with correct serialization
- JSON event_data roundtrips correctly
- Timestamps preserved

---

#### 1.3 Test Store Validator Signature ✅
```rust
#[tokio::test]
#[serial]
async fn test_store_validator_signature()
```
**What it tests:**
- Insert signature into `validator_signatures` table
- Signature hex encoding/decoding
- Foreign key relationships

**Success criteria:**
- Signature stored with correct hex format
- `signature_data` JSON stored correctly
- Can retrieve by event_hash and validator_id

---

#### 1.4 Test Duplicate Signature Prevention ✅
```rust
#[tokio::test]
#[serial]
async fn test_duplicate_signature_prevention()
```
**What it tests:**
- UNIQUE constraint on `(event_hash, validator_id)`
- Duplicate insertion handling

**Success criteria:**
- First signature succeeds
- Second signature from same validator fails or is ignored
- No database errors

---

#### 1.5 Test Signature Threshold Checking ✅
```rust
#[tokio::test]
#[serial]
async fn test_signature_threshold_checking()
```
**What it tests:**
- Count signatures for an event
- Detect when threshold (e.g., 3/3) is met
- Update message status to `ready_for_relay`

**Test flow:**
1. Create bridge message (status: `collecting`)
2. Store signature 1 → threshold not met
3. Store signature 2 → threshold not met
4. Store signature 3 → threshold met!
5. Verify status updated to `ready_for_relay`

**Success criteria:**
- `check_signature_threshold()` returns `None` until threshold
- Returns `Some(ReadyBridgeMessage)` when threshold met
- Message status updated in database

---

#### 1.6 Test Concurrent Signature Submissions ✅
```rust
#[tokio::test]
#[serial]
async fn test_concurrent_signature_submissions()
```
**What it tests:**
- Race conditions in signature storage
- Database transaction isolation
- No lost updates

**Test flow:**
1. Spawn 3 concurrent tasks
2. Each submits a signature for same event
3. Verify all 3 signatures stored
4. Verify no deadlocks or panics

**Success criteria:**
- All 3 signatures successfully stored
- No database deadlocks
- Threshold correctly computed

---

#### 1.7 Test Database Cleanup Operations ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_cleanup_operations()
```
**What it tests:**
- Delete old completed messages
- Delete old expired signatures
- Preserve recent data

**Test flow:**
1. Insert old signatures (24+ hours ago)
2. Insert recent signatures (< 1 hour ago)
3. Run cleanup with 12-hour threshold
4. Verify old deleted, recent preserved

**Success criteria:**
- Old records deleted
- Recent records preserved
- Cleanup count accurate

---

#### 1.8 Test Database Statistics Query ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_statistics_query()
```
**What it tests:**
- `get_stats()` aggregation queries
- Count by status
- Active validator count

**Success criteria:**
- Returns accurate counts
- Handles empty database
- Performant (< 100ms)

---

## Phase 2: Message Queue Integration Tests (6 Tests)

**Objective**: Verify all Redis operations work correctly

### Test Cases

#### 2.1 Test Redis Connection & Health Check ✅
```rust
#[tokio::test]
#[serial]
async fn test_redis_connection_and_health()
```
**What it tests:**
- Redis testcontainer startup
- Connection pool creation
- PING command

**Success criteria:**
- Redis starts within 5 seconds
- Health check returns true
- Connection pool available

---

#### 2.2 Test Publish Ready Message to Queue ✅
```rust
#[tokio::test]
#[serial]
async fn test_publish_ready_message_to_queue()
```
**What it tests:**
- LPUSH message to queue
- JSON serialization
- TTL setting on message key

**Success criteria:**
- Message added to queue
- Queue size increases
- Message key has TTL set

---

#### 2.3 Test Rate Limiting ✅
```rust
#[tokio::test]
#[serial]
async fn test_rate_limiting()
```
**What it tests:**
- Redis INCR for rate limiting
- Sliding window behavior
- TTL expiration

**Test flow:**
1. Set limit: 5 requests per 10 seconds
2. Make 5 requests → all succeed
3. Make 6th request → denied
4. Wait 10 seconds
5. Make request → succeeds (window reset)

**Success criteria:**
- First 5 requests allowed
- 6th request denied
- Counter resets after TTL

---

#### 2.4 Test Temporary Signature Storage ✅
```rust
#[tokio::test]
#[serial]
async fn test_temporary_signature_storage()
```
**What it tests:**
- Store signature with TTL
- Retrieve before expiration
- Verify auto-deletion after TTL

**Success criteria:**
- Signature stored with TTL
- Can retrieve before expiration
- Returns None after expiration

---

#### 2.5 Test Queue Size and Statistics ✅
```rust
#[tokio::test]
#[serial]
async fn test_queue_size_and_statistics()
```
**What it tests:**
- LLEN for queue size
- Memory usage stats
- Queue peek operation

**Success criteria:**
- Accurate queue size
- Stats return valid data
- Peek doesn't modify queue

---

#### 2.6 Test Message Cleanup ✅
```rust
#[tokio::test]
#[serial]
async fn test_message_cleanup()
```
**What it tests:**
- Expired message detection
- Cleanup operation
- Queue health

**Success criteria:**
- Expired keys detected
- Cleanup count accurate
- No corruption

---

## Phase 3: Signature Verification Tests (8 Tests)

**Objective**: Verify cryptographic signature verification

### Test Cases

#### 3.1 Test Valid Signature Verification ✅
```rust
#[tokio::test]
#[serial]
async fn test_valid_signature_verification()
```
**What it tests:**
- ECDSA signature recovery
- Address matching
- Message hash verification

**Test flow:**
1. Create validator with known private key
2. Sign message with ethers LocalWallet
3. Verify signature with aggregator

**Success criteria:**
- Signature verifies successfully
- Recovered address matches validator
- Message hash matches

---

#### 3.2 Test Invalid Signature Rejection ✅
```rust
#[tokio::test]
#[serial]
async fn test_invalid_signature_rejection()
```
**What it tests:**
- Malformed signature detection
- Wrong signer rejection
- Invalid message hash

**Test variants:**
- Signature signed by different key
- Corrupted signature bytes
- Wrong message hash

**Success criteria:**
- All invalid signatures rejected
- Proper error messages returned
- No false positives

---

#### 3.3 Test Unauthorized Validator Rejection ✅
```rust
#[tokio::test]
#[serial]
async fn test_unauthorized_validator_rejection()
```
**What it tests:**
- Validator whitelist enforcement
- Inactive validator rejection

**Test flow:**
1. Submit signature from unknown validator
2. Submit signature from inactive validator

**Success criteria:**
- Unknown validator rejected with `UnauthorizedValidator` error
- Inactive validator rejected

---

#### 3.4 Test Expired Signature Rejection ✅
```rust
#[tokio::test]
#[serial]
async fn test_expired_signature_rejection()
```
**What it tests:**
- Expiry timestamp validation
- Message age checking

**Test flow:**
1. Create signature with expiry = now - 1 minute
2. Submit to aggregator

**Success criteria:**
- Signature rejected with `MessageExpired` error
- Recent signatures still accepted

---

#### 3.5 Test Event Hash Mismatch ✅
```rust
#[tokio::test]
#[serial]
async fn test_event_hash_mismatch()
```
**What it tests:**
- Event hash computation
- Signature binding to specific event

**Test flow:**
1. Create signature for event A
2. Try to verify against event B

**Success criteria:**
- Verification fails with hash mismatch error
- No cross-event signature acceptance

---

#### 3.6 Test Message Hash Reconstruction ✅
```rust
#[tokio::test]
#[serial]
async fn test_message_hash_reconstruction()
```
**What it tests:**
- ABI encoding determinism
- Keccak256 hashing
- Nonce inclusion

**Success criteria:**
- Reconstructed hash matches signed hash
- Different nonces produce different hashes
- Encoding matches Solidity

---

#### 3.7 Test Batch Signature Verification ✅
```rust
#[tokio::test]
#[serial]
async fn test_batch_signature_verification()
```
**What it tests:**
- `verify_signatures()` for multiple signatures
- Duplicate validator detection
- Verification summary statistics

**Test flow:**
1. Create 3 signatures from 3 validators
2. Add 1 duplicate signature
3. Add 1 invalid signature
4. Verify batch

**Success criteria:**
- 3 valid signatures identified
- 1 duplicate rejected
- 1 invalid rejected
- Summary accurate

---

#### 3.8 Test Signature Timing Validation ✅
```rust
#[tokio::test]
#[serial]
async fn test_signature_timing_validation()
```
**What it tests:**
- `validate_message_timing()`
- Max age enforcement
- Future timestamp handling

**Success criteria:**
- Old signatures (> max_age) rejected
- Future expiry accepted
- Timestamp validation accurate

---

## Phase 4: Threshold Consensus Tests (7 Tests)

**Objective**: Verify threshold logic and state transitions

### Test Cases

#### 4.1 Test Sequential Signature Collection ✅
```rust
#[tokio::test]
#[serial]
async fn test_sequential_signature_collection()
```
**What it tests:**
- State progression: 0/3 → 1/3 → 2/3 → 3/3
- Threshold detection
- Message status transition

**Test flow:**
1. Submit signature 1 → `Collected { 1/3 }`
2. Submit signature 2 → `Collected { 2/3 }`
3. Submit signature 3 → `ThresholdMet { 3/3 }`
4. Verify message published to Redis queue

**Success criteria:**
- Correct progression of counts
- Status transitions at right time
- Message queued when threshold met

---

#### 4.2 Test Concurrent Signature Race ✅
```rust
#[tokio::test]
#[serial]
async fn test_concurrent_signature_race()
```
**What it tests:**
- Race condition when 3 signatures arrive simultaneously
- Database transaction isolation
- Only one "threshold met" trigger

**Test flow:**
1. Spawn 3 concurrent tasks
2. Each submits signature
3. Verify exactly one gets `ThresholdMet` result
4. Verify message published exactly once

**Success criteria:**
- No double-publishing to queue
- All signatures stored
- Threshold detected correctly

---

#### 4.3 Test Threshold with Different Configurations ✅
```rust
#[tokio::test]
#[serial]
async fn test_threshold_different_configurations()
```
**What it tests:**
- 2/3 threshold
- 3/5 threshold
- 5/7 threshold

**Success criteria:**
- Correct threshold for each config
- No off-by-one errors

---

#### 4.4 Test Duplicate Signature Handling ✅
```rust
#[tokio::test]
#[serial]
async fn test_duplicate_signature_handling()
```
**What it tests:**
- Duplicate signature detection before storage
- Duplicate not counted toward threshold

**Test flow:**
1. Submit signature from validator_1
2. Submit signature from validator_1 again
3. Verify second returns `Duplicate` result
4. Verify count still 1/3

**Success criteria:**
- Duplicate detected
- Count not incremented
- Proper error returned

---

#### 4.5 Test Mixed Valid/Invalid Signatures ✅
```rust
#[tokio::test]
#[serial]
async fn test_mixed_valid_invalid_signatures()
```
**What it tests:**
- Invalid signatures don't count toward threshold
- Valid signatures still collected

**Test flow:**
1. Submit valid signature (1/3)
2. Submit invalid signature → rejected
3. Submit valid signature (2/3)
4. Submit expired signature → rejected
5. Submit valid signature (3/3) → threshold met

**Success criteria:**
- Only valid signatures counted
- Invalid signatures rejected with proper errors
- Threshold reached with 3 valid

---

#### 4.6 Test Threshold Never Met ✅
```rust
#[tokio::test]
#[serial]
async fn test_threshold_never_met()
```
**What it tests:**
- Message stays in `collecting` status
- No queue publishing
- Cleanup of incomplete messages

**Test flow:**
1. Submit 2 signatures (2/3)
2. Wait for message to expire
3. Verify status stays `collecting` or becomes `expired`

**Success criteria:**
- Message not queued
- Status appropriate
- Cleanup works

---

#### 4.7 Test Threshold with Validator Rotation ✅
```rust
#[tokio::test]
#[serial]
async fn test_threshold_with_validator_rotation()
```
**What it tests:**
- Validator set changes mid-collection
- Signatures from deactivated validators

**Test flow:**
1. Submit 2 signatures from active validators
2. Deactivate validator_3
3. Try to submit signature from validator_3 → rejected
4. Activate validator_4
5. Submit signature from validator_4 → accepted
6. Threshold met

**Success criteria:**
- Deactivated validator rejected
- New validator accepted
- Threshold still works

---

## Phase 5: Security & Attack Tests (8 Tests)

**Objective**: Verify the aggregator is resilient to attacks

### Test Cases

#### 5.1 Test Replay Attack Prevention ✅
```rust
#[tokio::test]
#[serial]
async fn test_replay_attack_prevention()
```
**What it tests:**
- Same signature submitted twice for same event
- Same signature submitted for different event
- Nonce preventing replay

**Success criteria:**
- Duplicate signature rejected
- Cross-event replay rejected
- Nonce enforced

---

#### 5.2 Test DoS Attack via Rate Limiting ✅
```rust
#[tokio::test]
#[serial]
async fn test_dos_attack_rate_limiting()
```
**What it tests:**
- Rate limit enforcement per validator
- Burst request handling
- Rate limit reset after window

**Test flow:**
1. Submit 100 signatures rapidly from validator_1
2. Verify only first N (e.g., 60) accepted in 1 minute
3. Verify others rate-limited

**Success criteria:**
- Rate limit enforced
- Legitimate requests still work
- No service degradation

---

#### 5.3 Test Malicious Signature Attack ✅
```rust
#[tokio::test]
#[serial]
async fn test_malicious_signature_attack()
```
**What it tests:**
- Signature with wrong amount (attacker changes value)
- Signature with wrong recipient
- Signature verification catches tampering

**Test flow:**
1. Create signature for 1000 tokens
2. Modify amount to 1000000 tokens in event_data
3. Submit to aggregator
4. Verify signature verification fails

**Success criteria:**
- Tampered data detected
- Signature rejected
- No state corruption

---

#### 5.4 Test Sybil Attack with Fake Validators ✅
```rust
#[tokio::test]
#[serial]
async fn test_sybil_attack_fake_validators()
```
**What it tests:**
- Attacker creates signatures from unknown addresses
- Whitelist enforcement

**Test flow:**
1. Create 10 signatures from non-whitelisted validators
2. Submit all to aggregator
3. Verify all rejected

**Success criteria:**
- All unauthorized validators rejected
- No threshold progress
- No storage pollution

---

#### 5.5 Test Time-Based Attack (Expired Messages) ✅
```rust
#[tokio::test]
#[serial]
async fn test_time_based_attack()
```
**What it tests:**
- Old signatures rejected
- Future signatures (if allowed) handled
- Clock skew tolerance

**Success criteria:**
- Expired signatures rejected
- No stale data accepted

---

#### 5.6 Test SQL Injection Attack ✅
```rust
#[tokio::test]
#[serial]
async fn test_sql_injection_attack()
```
**What it tests:**
- Parameterized queries prevent SQL injection
- Special characters in validator_id
- Malicious input sanitization

**Test flow:**
1. Submit signature with validator_id = `"; DROP TABLE validators; --"`
2. Verify query succeeds safely
3. Verify tables still exist

**Success criteria:**
- No SQL injection possible
- Malicious input sanitized
- Database integrity maintained

---

#### 5.7 Test Resource Exhaustion Attack ✅
```rust
#[tokio::test]
#[serial]
async fn test_resource_exhaustion_attack()
```
**What it tests:**
- Large signature payloads
- Deep JSON nesting
- Memory limits

**Test flow:**
1. Submit signature with 10MB JSON payload
2. Verify rejection or graceful handling
3. Verify no memory leak

**Success criteria:**
- Oversized payloads rejected
- No OOM errors
- Service remains available

---

#### 5.8 Test Byzantine Validator Attack ✅
```rust
#[tokio::test]
#[serial]
async fn test_byzantine_validator_attack()
```
**What it tests:**
- 1 malicious validator signs wrong data
- 2 honest validators sign correct data
- Threshold not met with malicious signature

**Test flow:**
1. Validator_1 signs correct event
2. Validator_2 signs correct event
3. Validator_3 signs modified event (wrong amount)
4. Verify threshold not met (only 2/3 valid)

**Success criteria:**
- Malicious signature rejected
- Threshold requires 3 valid
- Honest validators unaffected

---

## Phase 6: Performance & Stress Tests (6 Tests)

**Objective**: Verify performance under load

### Test Cases

#### 6.1 Test High Throughput Signature Processing ✅
```rust
#[tokio::test]
#[serial]
async fn test_high_throughput_signature_processing()
```
**What it tests:**
- 1000 signatures submitted rapidly
- Database connection pool handling
- No bottlenecks

**Success criteria:**
- 1000 signatures processed in < 10 seconds
- No connection pool exhaustion
- All signatures stored correctly

---

#### 6.2 Test Concurrent Event Processing ✅
```rust
#[tokio::test]
#[serial]
async fn test_concurrent_event_processing()
```
**What it tests:**
- 100 different events, each collecting 3 signatures
- Parallel threshold checking
- No cross-event interference

**Success criteria:**
- All 100 events complete successfully
- All messages queued
- No race conditions

---

#### 6.3 Test Database Connection Pool Under Load ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_connection_pool_under_load()
```
**What it tests:**
- Pool exhaustion handling
- Wait queue behavior
- Connection recycling

**Test flow:**
1. Set pool size to 5 connections
2. Spawn 20 concurrent queries
3. Verify all complete successfully

**Success criteria:**
- Queries wait for available connections
- No deadlocks
- All queries complete

---

#### 6.4 Test Redis Connection Pool Under Load ✅
```rust
#[tokio::test]
#[serial]
async fn test_redis_connection_pool_under_load()
```
**What it tests:**
- Redis pool exhaustion
- Pipeline batching
- Connection reuse

**Success criteria:**
- High throughput maintained
- No connection errors
- Efficient connection usage

---

#### 6.5 Test Memory Usage Under Load ✅
```rust
#[tokio::test]
#[serial]
async fn test_memory_usage_under_load()
```
**What it tests:**
- Memory leaks
- In-memory cache limits
- Garbage collection

**Test flow:**
1. Process 10,000 signatures
2. Monitor memory usage
3. Verify memory doesn't grow unbounded

**Success criteria:**
- Memory usage stable
- No leaks detected
- Reasonable peak memory

---

#### 6.6 Test End-to-End Latency ✅
```rust
#[tokio::test]
#[serial]
async fn test_end_to_end_latency()
```
**What it tests:**
- Time from signature submission to queue publication
- 95th percentile latency
- Worst-case latency

**Success criteria:**
- Average latency < 100ms
- 95th percentile < 200ms
- 99th percentile < 500ms

---

## Phase 7: Failure & Recovery Tests (8 Tests)

**Objective**: Verify resilience and recovery

### Test Cases

#### 7.1 Test Database Connection Loss ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_connection_loss()
```
**What it tests:**
- Database container stop
- Connection retry logic
- Graceful degradation

**Test flow:**
1. Submit signature successfully
2. Stop PostgreSQL container
3. Try to submit signature → fails
4. Restart PostgreSQL
5. Wait for reconnection
6. Submit signature → succeeds

**Success criteria:**
- Connection loss detected
- Automatic reconnection works
- Service recovers

---

#### 7.2 Test Redis Connection Loss ✅
```rust
#[tokio::test]
#[serial]
async fn test_redis_connection_loss()
```
**What it tests:**
- Redis container stop
- Queue operation failure handling
- Recovery after Redis restart

**Success criteria:**
- Errors returned gracefully
- No panics
- Reconnection works

---

#### 7.3 Test Database Deadlock Recovery ✅
```rust
#[tokio::test]
#[serial]
async fn test_database_deadlock_recovery()
```
**What it tests:**
- Concurrent writes causing deadlock
- Retry logic
- Transaction isolation

**Test flow:**
1. Create scenario likely to cause deadlock
2. Verify deadlock detected and retried
3. Verify all operations eventually succeed

**Success criteria:**
- Deadlock detected
- Retry succeeds
- No data loss

---

#### 7.4 Test Partial Signature Storage Failure ✅
```rust
#[tokio::test]
#[serial]
async fn test_partial_signature_storage_failure()
```
**What it tests:**
- Database fails after storing 2/3 signatures
- No orphaned records
- Transaction rollback

**Success criteria:**
- Partial transaction rolled back
- No inconsistent state
- Retry works

---

#### 7.5 Test Queue Publication Failure ✅
```rust
#[tokio::test]
#[serial]
async fn test_queue_publication_failure()
```
**What it tests:**
- Threshold met but Redis fails
- Retry logic for queue publication
- Message not lost

**Test flow:**
1. Collect 3/3 signatures
2. Simulate Redis failure on publish
3. Verify retry or error handling
4. Verify message can be recovered

**Success criteria:**
- Publication failure detected
- Message not lost
- Retry succeeds

---

#### 7.6 Test Cleanup Service Resilience ✅
```rust
#[tokio::test]
#[serial]
async fn test_cleanup_service_resilience()
```
**What it tests:**
- Cleanup continues after errors
- No service disruption
- Partial cleanup handling

**Success criteria:**
- Cleanup errors logged, not fatal
- Service continues running
- Next cleanup attempt succeeds

---

#### 7.7 Test Graceful Shutdown ✅
```rust
#[tokio::test]
#[serial]
async fn test_graceful_shutdown()
```
**What it tests:**
- In-flight signature processing completes
- Database connections closed cleanly
- Redis connections closed
- No data loss

**Test flow:**
1. Submit 10 signatures
2. Trigger shutdown signal mid-processing
3. Verify all in-flight operations complete
4. Verify connections closed

**Success criteria:**
- No signatures lost
- Clean shutdown
- No resource leaks

---

#### 7.8 Test Recovery from Corrupted Data ✅
```rust
#[tokio::test]
#[serial]
async fn test_recovery_from_corrupted_data()
```
**What it tests:**
- Invalid JSON in database
- Corrupt signature bytes
- Graceful error handling

**Test flow:**
1. Insert corrupted data directly into DB
2. Try to query/process
3. Verify error handling
4. Verify service doesn't crash

**Success criteria:**
- Corrupted data detected
- Errors logged
- Service remains available

---

## Test Data Factory

### Helper Functions

```rust
// Create test validator configuration
pub fn create_test_validator(id: u8) -> ValidatorConfig;

// Create test bridge event (WTensor or Hypertensor)
pub fn create_test_bridge_event(event_type: BridgeType) -> BridgeEvent;

// Create valid signature for event
pub async fn create_valid_signature(
    validator_wallet: &LocalWallet,
    event: &BridgeEvent,
    nonce: u64,
) -> ValidatorSignature;

// Create expired signature
pub fn create_expired_signature(
    validator: &ValidatorConfig,
    event: &BridgeEvent,
) -> ValidatorSignature;

// Create invalid signature (wrong signer)
pub fn create_invalid_signature(
    validator: &ValidatorConfig,
    event: &BridgeEvent,
) -> ValidatorSignature;

// Create test aggregator config
pub fn create_test_aggregator_config(
    db_port: u16,
    redis_port: u16,
) -> AggregatorConfig;
```

---

## Success Criteria

### Overall Metrics

- ✅ **100% test pass rate**
- ✅ **Coverage**: All critical paths covered
- ✅ **Performance**: Average latency < 100ms
- ✅ **Resilience**: All failure scenarios handled gracefully
- ✅ **Security**: All attacks prevented

### Quality Gates

1. **No flaky tests**: All tests deterministic
2. **Fast execution**: Full suite < 5 minutes
3. **Clear failures**: Assertion messages informative
4. **Documentation**: Each test has clear purpose

---

## Running Tests

### Run All Integration Tests
```bash
cd aggregator
cargo test --test integration
```

### Run Specific Phase
```bash
cargo test --test integration database_tests
cargo test --test integration security_tests
```

### Run Single Test
```bash
cargo test --test integration test_valid_signature_verification
```

### With Logs
```bash
RUST_LOG=debug cargo test --test integration -- --nocapture
```

---

## Next Steps After Completion

1. **Relayer Integration Tests**: 23 tests for relayer component
2. **End-to-End Tests**: 20 full-system tests across all components
3. **Performance Benchmarks**: Formal benchmark suite
4. **Chaos Engineering**: Inject random failures
5. **CI/CD Integration**: Automated test runs on PR

---

## References

- Validator Integration Tests: `validator/INTEGRATION_TEST_PLAN.md`
- Database Schema: `aggregator/migrations/001_initial_schema.sql`
- API Documentation: `aggregator/README.md`

---

**Document Version**: 1.0  
**Last Updated**: 2025-01-16  
**Author**: Hypertensor Bridge Team  
**Status**: Ready for Implementation

