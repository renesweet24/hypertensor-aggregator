// Aggregator Integration Tests
// Run with: cargo test --test integration

// Import the main crate modules (integration tests are external to the crate)
// Package name uses hyphens, but Rust imports use underscores
extern crate hypertensor_bridge_aggregator;

// Re-export commonly used items for convenience
pub use hypertensor_bridge_aggregator::{aggregator, config, database, message_queue, types};

// Utilities module must be at crate root for integration tests
#[path = "../utils/mod.rs"]
mod utils;

// Test modules for each phase
mod database_tests;                  // Phase 1 - ✅ Implemented (9 tests)
mod message_queue_tests;             // Phase 2 - ✅ Implemented (7 tests)
mod signature_verification_tests;    // Phase 3 - ✅ Implemented (9 tests)
mod threshold_consensus_tests;       // Phase 4 - ✅ Implemented (8 tests)
mod security_tests;                  // Phase 5 - ✅ Implemented (9 tests)
mod performance_tests;               // Phase 6 - 🔄 Implementing (7 tests)
// mod failure_recovery_tests;       // Phase 7 - TODO (8 tests)

// Re-export utilities for use in test modules
pub use utils::*;

// Common test setup
#[allow(dead_code)]
fn init_test_logging() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

