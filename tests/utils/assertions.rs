// Custom assertions for integration tests

use hypertensor_bridge_aggregator::types::*;
use ethers::types::{Address, H256};

/// Assert that a signature is valid for a given event and validator
pub fn assert_signature_valid(
    signature: &ValidatorSignature,
    event: &BridgeEvent,
    validator_address: Address,
) {
    assert_eq!(
        signature.event_hash,
        event.hash(),
        "Signature event hash should match computed event hash"
    );
    
    assert_eq!(
        signature.validator_address,
        validator_address,
        "Signature validator address should match expected address"
    );
    
    assert!(
        signature.signature_data.expiry > chrono::Utc::now(),
        "Signature should not be expired"
    );
}

/// Assert that threshold has been met
pub fn assert_threshold_met(
    collected: usize,
    required: usize,
) {
    assert!(
        collected >= required,
        "Threshold not met: collected {} out of {} required",
        collected,
        required
    );
}

/// Assert that threshold has NOT been met
pub fn assert_threshold_not_met(
    collected: usize,
    required: usize,
) {
    assert!(
        collected < required,
        "Threshold should not be met: collected {} out of {} required",
        collected,
        required
    );
}

/// Assert that a message is in the ready queue
pub async fn assert_message_in_queue(
    queue: &hypertensor_bridge_aggregator::message_queue::MessageQueue,
    event_hash: H256,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let size = queue.get_queue_size().await?;
    assert!(size > 0, "Queue should not be empty");
    
    // Peek at messages to verify our message is there
    let messages = queue.peek_messages(size).await?;
    let found = messages.iter().any(|msg| msg.event_hash == event_hash);
    
    assert!(
        found,
        "Message with event_hash {:?} should be in queue",
        event_hash
    );
    
    Ok(())
}

/// Assert that message status is correct
pub fn assert_message_status(
    message: &ReadyBridgeMessage,
    expected_status: MessageStatus,
) {
    assert_eq!(
        message.status,
        expected_status,
        "Message status should be {:?}, got {:?}",
        expected_status,
        message.status
    );
}

/// Assert that signature count is correct
pub fn assert_signature_count(
    signatures: &[ValidatorSignature],
    expected_count: usize,
) {
    assert_eq!(
        signatures.len(),
        expected_count,
        "Expected {} signatures, got {}",
        expected_count,
        signatures.len()
    );
}

/// Assert that error is of expected type
pub fn assert_aggregator_error(
    error: &AggregatorError,
    expected_variant: &str,
) {
    let error_string = format!("{:?}", error);
    assert!(
        error_string.contains(expected_variant),
        "Expected error variant '{}', got: {}",
        expected_variant,
        error_string
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ethers::types::{Address, H256, U256, Signature};
    use std::str::FromStr;
    use uuid::Uuid;
    use chrono::{Utc, Duration};

    fn create_test_event() -> BridgeEvent {
        BridgeEvent {
            tx_hash: H256::from_str("0x1234567890123456789012345678901234567890123456789012345678901234").unwrap(),
            source_chain: 1,
            dest_chain: 42,
            bridge_type: BridgeType::WTensor,
            event_data: BridgeEventData::TokenBurnt {
                from: Address::random(),
                to: Address::random(),
                amount: U256::from_dec_str("1000000000000000000").unwrap(),
                sender: Address::random(),
            },
            block_number: 12345,
            timestamp: Utc::now(),
        }
    }

    fn create_test_signature(event: &BridgeEvent, validator_address: Address) -> ValidatorSignature {
        ValidatorSignature {
            id: Uuid::new_v4(),
            validator_id: "test_validator".to_string(),
            validator_address,
            signature: Signature {
                r: U256::from(1),
                s: U256::from(2),
                v: 27,
            },
            event_hash: event.hash(),
            message_hash: H256::random(),
            chain_id: 1,
            timestamp: Utc::now(),
            signature_data: SignatureData {
                bridge_event: event.clone(),
                nonce: 1,
                expiry: Utc::now() + Duration::minutes(5),
            },
        }
    }

    #[test]
    fn test_assert_signature_valid() {
        let event = create_test_event();
        let validator_address = Address::random();
        let signature = create_test_signature(&event, validator_address);

        // Should not panic
        assert_signature_valid(&signature, &event, validator_address);
    }

    #[test]
    fn test_assert_threshold_met() {
        assert_threshold_met(3, 3);
        assert_threshold_met(4, 3);
    }

    #[test]
    #[should_panic(expected = "Threshold not met")]
    fn test_assert_threshold_not_met_panics() {
        assert_threshold_met(2, 3);
    }

    #[test]
    fn test_assert_threshold_not_met() {
        assert_threshold_not_met(0, 3);
        assert_threshold_not_met(2, 3);
    }

    #[test]
    fn test_assert_message_status() {
        let event = create_test_event();
        let message = ReadyBridgeMessage {
            id: Uuid::new_v4(),
            event_hash: event.hash(),
            bridge_event: event,
            validator_signatures: vec![],
            created_at: Utc::now(),
            status: MessageStatus::ReadyForRelay,
        };

        assert_message_status(&message, MessageStatus::ReadyForRelay);
    }

    #[test]
    fn test_assert_signature_count() {
        let signatures = vec![];
        assert_signature_count(&signatures, 0);

        let event = create_test_event();
        let signatures = vec![
            create_test_signature(&event, Address::random()),
        ];
        assert_signature_count(&signatures, 1);
    }
}

