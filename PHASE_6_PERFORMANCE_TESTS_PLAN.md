# Phase 6: Performance & Stress Tests - Implementation Plan

## Overview

Phase 6 focuses on validating the aggregator's performance characteristics, scalability, and behavior under load. These tests ensure the system can handle production workloads and identify performance bottlenecks.

## Objectives

1. Measure high-volume signature processing throughput
2. Test system with large validator sets (100+ validators)
3. Validate concurrent event processing
4. Verify database connection pool limits
5. Test Redis queue under heavy load
6. Monitor memory usage under stress

## Test Cases

### Test 6.1: High-Volume Signature Processing
**Purpose**: Measure throughput of signature processing under load

**Test Scenario**:
- Process 1000 signatures across 100 events
- Each event requires 3 signatures for threshold
- Measure total processing time and throughput
- Verify all signatures are processed correctly

**Metrics**:
- Total time to process 1000 signatures
- Throughput (signatures/second)
- Success rate (should be 100%)
- Average processing time per signature

**Expected Performance**:
- Throughput: > 50 signatures/second
- Success rate: 100%
- No errors or timeouts

**Validates**:
- Signature processing efficiency
- Database write performance
- Queue publishing performance

---

### Test 6.2: Large Validator Set (100 Validators)
**Purpose**: Test system with many validators

**Test Scenario**:
- Configure 100 validators
- Require 67 signatures for threshold (67% consensus)
- Submit signatures from 70 validators for one event
- Verify threshold is reached correctly
- Measure processing time

**Metrics**:
- Time to process 67 signatures
- Time to detect threshold met
- Memory usage with 100 validator configs
- Query performance for large validator sets

**Expected Performance**:
- All 67 signatures processed in < 10 seconds
- Threshold detected immediately after 67th signature
- Memory usage remains reasonable (< 500MB)

**Validates**:
- Scalability to large validator sets
- Threshold detection with many validators
- Query efficiency

---

### Test 6.3: Concurrent Event Processing
**Purpose**: Validate parallel processing of multiple events

**Test Scenario**:
- Create 50 different events simultaneously
- Each event gets 3 signatures concurrently
- Total: 150 signatures across 50 events
- All submitted within 1 second
- Measure completion time and correctness

**Metrics**:
- Time to complete all 150 signatures
- Number of events reaching threshold
- Race conditions or errors
- Queue size during peak

**Expected Performance**:
- All 50 events reach threshold in < 15 seconds
- No race conditions or lost signatures
- Queue handles concurrent publishing

**Validates**:
- Thread safety under concurrent load
- Database transaction isolation
- Queue reliability under load
- Mutex contention handling

---

### Test 6.4: Database Connection Pool Stress
**Purpose**: Test database pool limits and recovery

**Test Scenario**:
- Configure connection pool (default: 10 connections)
- Spawn 50 concurrent tasks
- Each task attempts database operations
- Some tasks will wait for available connections
- Measure wait times and success rate

**Metrics**:
- Connection acquisition time (percentiles: p50, p95, p99)
- Number of tasks waiting for connections
- Task completion time
- Pool saturation duration

**Expected Behavior**:
- All tasks eventually complete successfully
- No connection timeouts (within reason)
- Pool efficiently manages connections
- Graceful handling of contention

**Validates**:
- Connection pool configuration
- Deadlock prevention
- Connection reuse
- Backpressure handling

---

### Test 6.5: Redis Queue Under Load
**Purpose**: Test message queue performance at scale

**Test Scenario**:
- Publish 500 messages to Redis queue rapidly
- Each message is a ready-to-relay event
- Measure publish throughput
- Fetch all messages in batches
- Verify no messages lost

**Metrics**:
- Publish throughput (messages/second)
- Fetch throughput (messages/second)
- Queue size tracking accuracy
- Message delivery guarantee (100%)

**Expected Performance**:
- Publish: > 100 messages/second
- Fetch: > 200 messages/second
- Zero message loss
- Accurate queue size

**Validates**:
- Redis queue scalability
- Message serialization performance
- Queue operations under load

---

### Test 6.6: Memory Usage Under Stress
**Purpose**: Monitor memory consumption during heavy load

**Test Scenario**:
- Baseline: Measure memory at startup
- Load: Process 500 signatures
- Peak: Submit all at once
- Post-load: Wait 5 seconds, measure again
- Verify no memory leaks

**Metrics**:
- Baseline memory usage
- Peak memory usage during load
- Post-load memory (should return near baseline)
- Memory growth rate

**Expected Behavior**:
- Peak memory < 1GB
- Post-load memory returns to baseline + small overhead
- No unbounded memory growth
- Efficient memory cleanup

**Validates**:
- Memory leak prevention
- Resource cleanup
- Efficient data structures

---

## Implementation Strategy

### Phase 6A: Throughput Tests (Tests 6.1, 6.5)
- Focus on raw performance numbers
- Measure signatures/second and messages/second
- Estimated time: 30 minutes

### Phase 6B: Scalability Tests (Tests 6.2, 6.3)
- Focus on scaling to many validators/events
- Test concurrent processing
- Estimated time: 30 minutes

### Phase 6C: Resource Tests (Tests 6.4, 6.6)
- Focus on resource management
- Database pools and memory
- Estimated time: 30 minutes

**Total Estimated Time**: ~1.5 hours

## Test Data Requirements

### High Volume
- 1000 signatures
- 100 events
- 500 queue messages

### Large Validator Set
- 100 validator configurations
- 70 concurrent signature submissions

### Concurrent Events
- 50 unique events
- 3 validators per event
- All submitted concurrently

## Success Criteria

- ✅ All 6 performance tests passing
- ✅ Throughput meets minimum requirements
- ✅ System handles 100 validators
- ✅ Concurrent processing works correctly
- ✅ Connection pool doesn't deadlock
- ✅ Redis queue scales efficiently
- ✅ No memory leaks detected

## Performance Targets

| Metric | Target | Critical |
|--------|--------|----------|
| Signature throughput | > 50/s | > 20/s |
| Queue throughput (publish) | > 100/s | > 50/s |
| Queue throughput (fetch) | > 200/s | > 100/s |
| Large validator set time | < 10s | < 20s |
| Concurrent events time | < 15s | < 30s |
| Peak memory | < 1GB | < 2GB |
| Connection pool wait | < 1s (p95) | < 5s (p99) |

## Files to Create/Modify

### New Files
- `tests/integration/performance_tests.rs` (~500 lines)
- `PHASE_6_PERFORMANCE_TESTS_COMPLETE.md` (documentation)

### Modified Files
- `tests/integration/mod.rs` (register performance_tests module)

### Potential Optimizations
If tests reveal performance issues:
- Database query optimization
- Connection pool tuning
- Redis pipeline usage
- Batch processing improvements

## Risk Assessment

**Low Risk Tests**: 6.1, 6.2, 6.5
- Straightforward performance measurement
- No system changes required

**Medium Risk Tests**: 6.3, 6.4
- May expose race conditions
- Could reveal resource contention
- Require careful concurrency handling

**High Risk Test**: 6.6
- Memory measurement can be tricky
- Platform-dependent behavior
- May need to adjust expectations

**Mitigation**:
- Use realistic performance targets
- Allow flexibility in timing assertions
- Focus on trends rather than absolute numbers
- Test in isolation with `#[serial]`

## Testing Notes

1. **Performance tests are slower** - Total runtime may be 60-90 seconds
2. **Environment-dependent** - Results vary by hardware
3. **Use `#[serial]`** - Avoid interference between tests
4. **Timing assertions** - Use reasonable margins (±20%)
5. **Measure trends** - Focus on "no worse than X" rather than exact numbers

## Timeline

- **Phase 6A**: 30 minutes (Throughput tests)
- **Phase 6B**: 30 minutes (Scalability tests)
- **Phase 6C**: 30 minutes (Resource tests)
- **Documentation**: 15 minutes
- **Total**: ~2 hours

## Next Steps

1. Create `performance_tests.rs` skeleton
2. Implement Phase 6A (Throughput)
3. Implement Phase 6B (Scalability)
4. Implement Phase 6C (Resources)
5. Run all tests and adjust thresholds
6. Create completion documentation

---

**Status**: Planning Complete  
**Ready to Implement**: ✅  
**Expected Outcome**: 6 additional performance tests, 63/71 total tests

