use crate::config::RedisConfig;
use crate::types::{AggregatorError, ReadyBridgeMessage};
use deadpool_redis::{Config, Pool, Runtime};
use deadpool_redis::redis::AsyncCommands;
use serde_json;
use tracing::{info, error, debug};

/// Message queue for communicating with relayers
#[derive(Clone)]
pub struct MessageQueue {
    pool: Pool,
    queue_name: String,
    signature_ttl: u64,
}

impl MessageQueue {
    /// Create a new message queue instance
    pub async fn new(config: &RedisConfig) -> Result<Self, AggregatorError> {
        let redis_config = Config::from_url(&config.url);
        let pool = redis_config
            .create_pool(Some(Runtime::Tokio1))
            .map_err(|e| AggregatorError::Redis(
                redis::RedisError::from((redis::ErrorKind::InvalidClientConfig, "Failed to create pool", format!("{}", e)))
            ))?;

        let queue = MessageQueue {
            pool,
            queue_name: config.queue_name.clone(),
            signature_ttl: config.signature_ttl,
        };

        // Test connection
        queue.health_check().await?;
        info!("Redis connection established successfully");

        Ok(queue)
    }

    /// Health check - verify Redis connectivity
    pub async fn health_check(&self) -> Result<bool, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let pong: String = deadpool_redis::redis::cmd("PING").query_async(&mut conn).await?;
        Ok(pong == "PONG")
    }

    /// Publish a ready message to the relayer queue
    pub async fn publish_ready_message(&self, message: &ReadyBridgeMessage) -> Result<(), AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let serialized = serde_json::to_string(message)?;
        
        // Push to the queue
        let queue_size: i64 = conn.lpush(&self.queue_name, &serialized).await?;
        
        // Set expiration on the message
        let message_key = format!("{}:msg:{}", self.queue_name, message.id);
        let _: () = conn.set_ex(&message_key, &serialized, self.signature_ttl as usize).await?;

        info!("Published ready message to queue: {} (queue size: {})", message.event_hash, queue_size);
        debug!("Message details: {}", serialized);

        Ok(())
    }

    /// Get the current queue size
    #[allow(dead_code)]
    pub async fn get_queue_size(&self) -> Result<i64, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let size: i64 = conn.llen(&self.queue_name).await?;
        Ok(size)
    }

    /// Get queue statistics
    pub async fn get_stats(&self) -> Result<QueueStats, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let queue_size: i64 = conn.llen(&self.queue_name).await?;
        
        // Get Redis info
        let info: String = deadpool_redis::redis::cmd("INFO").arg("memory").query_async(&mut conn).await?;
        let memory_usage = parse_redis_memory_info(&info);

        Ok(QueueStats {
            queue_size,
            memory_usage_bytes: memory_usage,
            connected_clients: 0, // Would need additional Redis commands
        })
    }

    /// Peek at messages in the queue without removing them
    #[allow(dead_code)]
    pub async fn peek_messages(&self, count: i64) -> Result<Vec<ReadyBridgeMessage>, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let messages: Vec<String> = conn.lrange(&self.queue_name, 0, (count - 1) as isize).await?;
        
        let mut ready_messages = Vec::new();
        for msg_str in messages {
            match serde_json::from_str::<ReadyBridgeMessage>(&msg_str) {
                Ok(message) => ready_messages.push(message),
                Err(e) => error!("Failed to deserialize message from queue: {}", e),
            }
        }

        Ok(ready_messages)
    }

    /// Remove processed messages from the queue
    #[allow(dead_code)]
    pub async fn acknowledge_message(&self, message_id: &str) -> Result<(), AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        // Remove the message tracking key
        let message_key = format!("{}:msg:{}", self.queue_name, message_id);
        let _: () = conn.del(&message_key).await?;

        debug!("Acknowledged message: {}", message_id);
        Ok(())
    }

    /// Clean up expired messages
    pub async fn cleanup_expired_messages(&self) -> Result<u64, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        // Get all message keys
        let pattern = format!("{}:msg:*", self.queue_name);
        let keys: Vec<String> = conn.keys(&pattern).await?;
        
        let mut cleaned_count = 0u64;
        for key in keys {
            // Check if key exists (Redis TTL will auto-delete)
            let exists: bool = conn.exists(&key).await?;
            if !exists {
                cleaned_count += 1;
            }
        }

        if cleaned_count > 0 {
            info!("Cleaned up {} expired messages", cleaned_count);
        }

        Ok(cleaned_count)
    }

    /// Store temporary signature data with TTL
    #[allow(dead_code)]
    pub async fn store_temp_signature(
        &self, 
        event_hash: &str, 
        validator_id: &str, 
        signature_data: &serde_json::Value
    ) -> Result<(), AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let key = format!("sig:{}:{}", event_hash, validator_id);
        let serialized = serde_json::to_string(signature_data)?;
        
        let _: () = conn.set_ex(&key, &serialized, self.signature_ttl as usize).await?;
        
        debug!("Stored temporary signature: {}", key);
        Ok(())
    }

    /// Get temporary signature data
    #[allow(dead_code)]
    pub async fn get_temp_signature(
        &self, 
        event_hash: &str, 
        validator_id: &str
    ) -> Result<Option<serde_json::Value>, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let key = format!("sig:{}:{}", event_hash, validator_id);
        let result: Option<String> = conn.get(&key).await?;
        
        if let Some(data) = result {
            let signature_data: serde_json::Value = serde_json::from_str(&data)?;
            Ok(Some(signature_data))
        } else {
            Ok(None)
        }
    }

    /// Set rate limiting for validator
    pub async fn check_rate_limit(
        &self, 
        validator_id: &str, 
        limit: u32, 
        window_seconds: u64
    ) -> Result<bool, AggregatorError> {
        let mut conn = self.pool.get().await
            .map_err(|e| AggregatorError::Internal(format!("Failed to get Redis connection: {}", e)))?;

        let key = format!("rate_limit:{}", validator_id);
        
        // Use Redis INCR with EXPIRE for sliding window rate limiting
        let current_count: i64 = conn.incr(&key, 1).await?;
        
        if current_count == 1 {
            // First request in window, set expiration
            let _: () = conn.expire(&key, window_seconds as usize).await?;
        }

        let allowed = current_count <= limit as i64;
        
        if !allowed {
            debug!("Rate limit exceeded for validator {}: {} requests", validator_id, current_count);
        }

        Ok(allowed)
    }

    /// Get connection pool statistics
    #[allow(dead_code)]
    pub async fn get_pool_stats(&self) -> PoolStats {
        let status = self.pool.status();
        PoolStats {
            max_size: status.max_size,
            size: status.size,
            available: status.available,
        }
    }
}

/// Statistics about the message queue
#[derive(Debug, Clone)]
pub struct QueueStats {
    pub queue_size: i64,
    #[allow(dead_code)]
    pub memory_usage_bytes: u64,
    #[allow(dead_code)]
    pub connected_clients: u32,
}

/// Connection pool statistics
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PoolStats {
    pub max_size: usize,
    pub size: usize,
    pub available: usize,
}

/// Parse Redis memory usage from INFO command output
fn parse_redis_memory_info(info: &str) -> u64 {
    for line in info.lines() {
        if line.starts_with("used_memory:") {
            if let Some(value) = line.split(':').nth(1) {
                return value.trim().parse::<u64>().unwrap_or(0);
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BridgeEvent, BridgeEventData, BridgeType, MessageStatus};
    use chrono::Utc;
    use ethers::types::{Address, H256, U256};
    use uuid::Uuid;

    #[tokio::test]
    async fn test_message_queue_operations() {
        let config = RedisConfig {
            url: "redis://localhost:6379".to_string(),
            max_connections: 10,
            queue_name: "test_queue".to_string(),
            signature_ttl: 3600,
        };

        let queue = MessageQueue::new(&config).await.unwrap();

        // Test health check
        assert!(queue.health_check().await.unwrap());

        // Test queue size
        let initial_size = queue.get_queue_size().await.unwrap();
        assert!(initial_size >= 0);

        // Test publishing a message
        let bridge_event = BridgeEvent {
            tx_hash: H256::random(),
            source_chain: 1,
            dest_chain: 8453,
            bridge_type: BridgeType::WTensor,
            event_data: BridgeEventData::TokenBurnt {
                from: Address::random(),
                to: Address::random(),
                amount: U256::from(1000),
                sender: Address::random(),
            },
            block_number: 12345,
            timestamp: Utc::now(),
        };

        let ready_message = ReadyBridgeMessage {
            id: Uuid::new_v4(),
            event_hash: bridge_event.hash(),
            bridge_event,
            validator_signatures: vec![],
            created_at: Utc::now(),
            status: MessageStatus::ReadyForRelay,
        };

        queue.publish_ready_message(&ready_message).await.unwrap();

        // Check queue size increased
        let new_size = queue.get_queue_size().await.unwrap();
        assert_eq!(new_size, initial_size + 1);
    }
}
