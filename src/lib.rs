// Hypertensor Bridge Aggregator Library
//
// This file exposes the aggregator modules as a library so they can be tested
// by integration tests and potentially reused by other crates.

pub mod aggregator;
pub mod api;
pub mod config;
pub mod database;
pub mod message_queue;
pub mod monitoring;
pub mod signature_verifier;
pub mod types;

// Re-export commonly used items
pub use aggregator::MessageAggregator;
pub use config::AggregatorConfig;
pub use database::Database;
pub use message_queue::MessageQueue;
pub use signature_verifier::SignatureVerifier;
pub use types::*;

