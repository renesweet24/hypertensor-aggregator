// Test aggregator helpers for creating test configurations and instances

use hypertensor_bridge_aggregator::{config::*, aggregator::MessageAggregator, database::Database, message_queue::MessageQueue, types::ValidatorConfig};
use super::test_data_factory::create_test_validator;
use std::sync::Arc;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Create a test aggregator configuration
pub fn create_test_aggregator_config(
    postgres_port: u16,
    redis_port: u16,
    required_signatures: usize,
    total_validators: usize,
) -> AggregatorConfig {
    // Create validator list
    let validators = (1..=total_validators)
        .map(|i| {
            let validator = create_test_validator(i as u8);
            ValidatorConfigItem {
                id: validator.id,
                address: format!("0x{:x}", validator.address),
                public_key: validator.public_key,
                stake_amount: validator.stake_amount.to_string(),
                active: validator.active,
            }
        })
        .collect();

    AggregatorConfig {
        server: ServerConfig {
            host: "127.0.0.1".to_string(),
            port: 8080,
            tls_enabled: false,
            tls_cert_path: None,
            tls_key_path: None,
        },
        database: DatabaseConfig {
            host: "localhost".to_string(),
            port: postgres_port,
            user: "postgres".to_string(),
            password: "postgres".to_string(),
            dbname: "postgres".to_string(),
            max_connections: 10,
            ssl_mode: "disable".to_string(),
        },
        redis: RedisConfig {
            url: format!("redis://localhost:{}", redis_port),
            max_connections: 5,
            queue_name: format!("test_queue_{}", std::process::id()),
            signature_ttl: 3600,
        },
        validators: ValidatorsConfig {
            required_signatures,
            total_validators,
            list: validators,
        },
        security: SecurityConfig {
            api_key_required: false, // Disable for tests
            rate_limit_per_minute: 1000, // High limit for tests
            signature_verification: true,
            message_expiry_seconds: 300,
        },
        logging: LoggingConfig {
            level: "debug".to_string(),
            format: "plain".to_string(),
        },
        metrics: MetricsConfig {
            enabled: false, // Disable for tests
            port: 9090,
            path: "/metrics".to_string(),
        },
        health: HealthConfig {
            port: 8081,
            path: "/health".to_string(),
        },
    }
}

/// Builder for creating test aggregators with custom configurations
pub struct TestAggregatorBuilder {
    config: AggregatorConfig,
}

impl TestAggregatorBuilder {
    pub fn new(postgres_port: u16, redis_port: u16) -> Self {
        Self {
            config: create_test_aggregator_config(postgres_port, redis_port, 3, 3),
        }
    }

    pub fn with_required_signatures(mut self, required: usize) -> Self {
        self.config.validators.required_signatures = required;
        self
    }

    pub fn with_total_validators(mut self, total: usize) -> Self {
        self.config.validators.total_validators = total;
        // Regenerate validator list
        self.config.validators.list = (1..=total)
            .map(|i| {
                let validator = create_test_validator(i as u8);
                ValidatorConfigItem {
                    id: validator.id,
                    address: format!("{:?}", validator.address),
                    public_key: validator.public_key,
                    stake_amount: validator.stake_amount.to_string(),
                    active: validator.active,
                }
            })
            .collect();
        self
    }

    pub fn with_message_expiry(mut self, seconds: u64) -> Self {
        self.config.security.message_expiry_seconds = seconds;
        self
    }

    pub fn with_rate_limit(mut self, per_minute: u32) -> Self {
        self.config.security.rate_limit_per_minute = per_minute;
        self
    }

    pub async fn build(self) -> Result<MessageAggregator, BoxError> {
        Ok(MessageAggregator::new(self.config).await?)
    }

    pub fn config(&self) -> &AggregatorConfig {
        &self.config
    }
}

/// Simpler test helper for creating aggregators with custom validator sets
pub struct TestAggregator {
    database_config: DatabaseConfig,
    redis_config: RedisConfig,
    validators: Vec<ValidatorConfig>,
    required_signatures: usize,
}

/// Wrapper around MessageAggregator that provides access to internal components for testing
#[derive(Clone)]
pub struct TestAggregatorInstance {
    aggregator: Arc<MessageAggregator>,
    database: Database,
    message_queue: MessageQueue,
}

impl TestAggregator {
    pub fn new(database_config: DatabaseConfig, redis_config: RedisConfig) -> Self {
        Self {
            database_config,
            redis_config,
            validators: Vec::new(),
            required_signatures: 3,
        }
    }

    pub fn with_validators(mut self, validators: Vec<ValidatorConfig>) -> Self {
        self.validators = validators;
        self
    }

    pub fn with_required_signatures(mut self, required: usize) -> Self {
        self.required_signatures = required;
        self
    }

    pub async fn start(self) -> Result<TestAggregatorInstance, BoxError> {
        // Create validator config items
        let validator_items: Vec<ValidatorConfigItem> = self.validators.iter().map(|v| {
            ValidatorConfigItem {
                id: v.id.clone(),
                address: format!("0x{:x}", v.address), // Hex format without debug markers
                public_key: v.public_key.clone(),
                stake_amount: v.stake_amount.to_string(),
                active: v.active,
            }
        }).collect();

        let config = AggregatorConfig {
            server: ServerConfig {
                host: "127.0.0.1".to_string(),
                port: 8080,
                tls_enabled: false,
                tls_cert_path: None,
                tls_key_path: None,
            },
            database: self.database_config.clone(),
            redis: self.redis_config.clone(),
            validators: ValidatorsConfig {
                required_signatures: self.required_signatures,
                total_validators: self.validators.len(),
                list: validator_items,
            },
            security: SecurityConfig {
                api_key_required: false,
                rate_limit_per_minute: 1000,
                signature_verification: true,
                message_expiry_seconds: 300,
            },
            logging: LoggingConfig {
                level: "debug".to_string(),
                format: "plain".to_string(),
            },
            metrics: MetricsConfig {
                enabled: false,
                port: 9090,
                path: "/metrics".to_string(),
            },
            health: HealthConfig {
                port: 8081,
                path: "/health".to_string(),
            },
        };

        // Initialize database (schema already initialized by TestEnvironment)
        let database = Database::new(&config.database).await?;
        
        // Insert validators
        for validator in &self.validators {
            database.upsert_validator(validator).await?;
        }

        // Create message queue
        let message_queue = MessageQueue::new(&config.redis).await?;

        // Create aggregator
        let aggregator = Arc::new(MessageAggregator::new(config).await?);

        Ok(TestAggregatorInstance {
            aggregator,
            database,
            message_queue,
        })
    }
}

impl TestAggregatorInstance {
    pub fn get_database(&self) -> &Database {
        &self.database
    }

    pub fn get_message_queue(&self) -> &MessageQueue {
        &self.message_queue
    }
}

impl std::ops::Deref for TestAggregatorInstance {
    type Target = Arc<MessageAggregator>;

    fn deref(&self) -> &Self::Target {
        &self.aggregator
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_test_aggregator_config() {
        let config = create_test_aggregator_config(5432, 6379, 3, 3);

        assert_eq!(config.database.port, 5432);
        assert_eq!(config.redis.url, "redis://localhost:6379");
        assert_eq!(config.validators.required_signatures, 3);
        assert_eq!(config.validators.total_validators, 3);
        assert_eq!(config.validators.list.len(), 3);
    }

    #[test]
    fn test_aggregator_builder() {
        let builder = TestAggregatorBuilder::new(5432, 6379)
            .with_required_signatures(2)
            .with_total_validators(5)
            .with_message_expiry(600)
            .with_rate_limit(100);

        let config = builder.config();
        assert_eq!(config.validators.required_signatures, 2);
        assert_eq!(config.validators.total_validators, 5);
        assert_eq!(config.validators.list.len(), 5);
        assert_eq!(config.security.message_expiry_seconds, 600);
        assert_eq!(config.security.rate_limit_per_minute, 100);
    }
}

