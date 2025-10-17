use crate::types::{ValidatorConfig, AggregatorError};
use ethers::types::{Address, U256};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::Path};

/// Main aggregator configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatorConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub validators: ValidatorsConfig,
    pub security: SecurityConfig,
    pub logging: LoggingConfig,
    pub metrics: MetricsConfig,
    pub health: HealthConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub tls_enabled: bool,
    pub tls_cert_path: Option<String>,
    pub tls_key_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub dbname: String,
    pub max_connections: u32,
    pub ssl_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedisConfig {
    pub url: String,
    pub max_connections: u32,
    pub queue_name: String,
    pub signature_ttl: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatorsConfig {
    pub required_signatures: usize,
    pub total_validators: usize,
    pub list: Vec<ValidatorConfigItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidatorConfigItem {
    pub id: String,
    pub address: String,
    pub public_key: String,
    pub stake_amount: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub api_key_required: bool,
    pub rate_limit_per_minute: u32,
    pub signature_verification: bool,
    pub message_expiry_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsConfig {
    pub enabled: bool,
    pub port: u16,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthConfig {
    pub port: u16,
    pub path: String,
}

impl AggregatorConfig {
    /// Load configuration from TOML file
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> Result<Self, AggregatorError> {
        let content = fs::read_to_string(path)
            .map_err(|e| AggregatorError::Configuration(format!("Failed to read config file: {}", e)))?;
        
        let config: AggregatorConfig = toml::from_str(&content)
            .map_err(|e| AggregatorError::Configuration(format!("Failed to parse config: {}", e)))?;
        
        config.validate()?;
        Ok(config)
    }

    /// Load configuration from environment variables
    pub fn load_from_env() -> Result<Self, AggregatorError> {
        dotenv::dotenv().ok(); // Load .env file if present

        let config = AggregatorConfig {
            server: ServerConfig {
                host: std::env::var("AGGREGATOR_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
                port: std::env::var("AGGREGATOR_PORT")
                    .unwrap_or_else(|_| "8080".to_string())
                    .parse()
                    .map_err(|e| AggregatorError::Configuration(format!("Invalid port: {}", e)))?,
                tls_enabled: std::env::var("AGGREGATOR_TLS_ENABLED")
                    .unwrap_or_else(|_| "false".to_string())
                    .parse()
                    .unwrap_or(false),
                tls_cert_path: std::env::var("AGGREGATOR_TLS_CERT").ok(),
                tls_key_path: std::env::var("AGGREGATOR_TLS_KEY").ok(),
            },
            database: DatabaseConfig {
                host: std::env::var("DATABASE_HOST").unwrap_or_else(|_| "localhost".to_string()),
                port: std::env::var("DATABASE_PORT")
                    .unwrap_or_else(|_| "5432".to_string())
                    .parse()
                    .map_err(|e| AggregatorError::Configuration(format!("Invalid database port: {}", e)))?,
                user: std::env::var("DATABASE_USER")
                    .map_err(|_| AggregatorError::Configuration("DATABASE_USER required".to_string()))?,
                password: std::env::var("DATABASE_PASSWORD")
                    .map_err(|_| AggregatorError::Configuration("DATABASE_PASSWORD required".to_string()))?,
                dbname: std::env::var("DATABASE_NAME")
                    .map_err(|_| AggregatorError::Configuration("DATABASE_NAME required".to_string()))?,
                max_connections: std::env::var("DATABASE_MAX_CONNECTIONS")
                    .unwrap_or_else(|_| "20".to_string())
                    .parse()
                    .unwrap_or(20),
                ssl_mode: std::env::var("DATABASE_SSL_MODE").unwrap_or_else(|_| "prefer".to_string()),
            },
            redis: RedisConfig {
                url: std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_string()),
                max_connections: std::env::var("REDIS_MAX_CONNECTIONS")
                    .unwrap_or_else(|_| "10".to_string())
                    .parse()
                    .unwrap_or(10),
                queue_name: std::env::var("REDIS_QUEUE_NAME").unwrap_or_else(|_| "bridge_messages".to_string()),
                signature_ttl: std::env::var("REDIS_SIGNATURE_TTL")
                    .unwrap_or_else(|_| "3600".to_string())
                    .parse()
                    .unwrap_or(3600),
            },
            validators: ValidatorsConfig {
                required_signatures: std::env::var("REQUIRED_SIGNATURES")
                    .unwrap_or_else(|_| "3".to_string())
                    .parse()
                    .unwrap_or(3),
                total_validators: std::env::var("TOTAL_VALIDATORS")
                    .unwrap_or_else(|_| "3".to_string())
                    .parse()
                    .unwrap_or(3),
                list: vec![], // Need to be loaded from config file
            },
            security: SecurityConfig {
                api_key_required: std::env::var("API_KEY_REQUIRED")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
                rate_limit_per_minute: std::env::var("RATE_LIMIT_PER_MINUTE")
                    .unwrap_or_else(|_| "100".to_string())
                    .parse()
                    .unwrap_or(100),
                signature_verification: std::env::var("SIGNATURE_VERIFICATION")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
                message_expiry_seconds: std::env::var("MESSAGE_EXPIRY_SECONDS")
                    .unwrap_or_else(|_| "300".to_string())
                    .parse()
                    .unwrap_or(300),
            },
            logging: LoggingConfig {
                level: std::env::var("LOG_LEVEL").unwrap_or_else(|_| "info".to_string()),
                format: std::env::var("LOG_FORMAT").unwrap_or_else(|_| "json".to_string()),
            },
            metrics: MetricsConfig {
                enabled: std::env::var("METRICS_ENABLED")
                    .unwrap_or_else(|_| "true".to_string())
                    .parse()
                    .unwrap_or(true),
                port: std::env::var("METRICS_PORT")
                    .unwrap_or_else(|_| "9090".to_string())
                    .parse()
                    .unwrap_or(9090),
                path: std::env::var("METRICS_PATH").unwrap_or_else(|_| "/metrics".to_string()),
            },
            health: HealthConfig {
                port: std::env::var("HEALTH_PORT")
                    .unwrap_or_else(|_| "8081".to_string())
                    .parse()
                    .unwrap_or(8081),
                path: std::env::var("HEALTH_PATH").unwrap_or_else(|_| "/health".to_string()),
            },
        };

        config.validate()?;
        Ok(config)
    }

    /// Validate the configuration
    pub fn validate(&self) -> Result<(), AggregatorError> {
        // Validate required signatures
        if self.validators.required_signatures == 0 {
            return Err(AggregatorError::Configuration("required_signatures must be > 0".to_string()));
        }

        if self.validators.required_signatures > self.validators.total_validators {
            return Err(AggregatorError::Configuration(
                "required_signatures cannot exceed total_validators".to_string()
            ));
        }

        // Validate validator configuration
        if self.validators.list.len() != self.validators.total_validators {
            return Err(AggregatorError::Configuration(
                format!("Expected {} validators, found {}", self.validators.total_validators, self.validators.list.len())
            ));
        }

        // Validate each validator
        for validator in &self.validators.list {
            // Validate address format
            validator.address.parse::<Address>()
                .map_err(|e| AggregatorError::Configuration(
                    format!("Invalid validator address {}: {}", validator.address, e)
                ))?;

            // Validate stake amount
            validator.stake_amount.parse::<U256>()
                .map_err(|e| AggregatorError::Configuration(
                    format!("Invalid stake amount for validator {}: {}", validator.id, e)
                ))?;
        }

        // Validate ports
        if self.server.port == self.metrics.port || self.server.port == self.health.port {
            return Err(AggregatorError::Configuration("Port conflicts detected".to_string()));
        }

        Ok(())
    }

    /// Get validator configurations as a HashMap for quick lookup
    #[allow(dead_code)]
    pub fn get_validator_map(&self) -> Result<HashMap<Address, ValidatorConfig>, AggregatorError> {
        let mut map = HashMap::new();
        
        for validator in &self.validators.list {
            let address = validator.address.parse::<Address>()
                .map_err(|e| AggregatorError::Configuration(format!("Invalid address: {}", e)))?;
            
            let stake_amount = validator.stake_amount.parse::<U256>()
                .map_err(|e| AggregatorError::Configuration(format!("Invalid stake amount: {}", e)))?;

            let config = ValidatorConfig {
                id: validator.id.clone(),
                address,
                public_key: validator.public_key.clone(),
                stake_amount,
                active: validator.active,
            };

            map.insert(address, config);
        }

        Ok(map)
    }

    /// Get database connection string
    #[allow(dead_code)]
    pub fn database_url(&self) -> String {
        format!(
            "postgresql://{}:{}@{}:{}/{}",
            self.database.user,
            self.database.password,
            self.database.host,
            self.database.port,
            self.database.dbname
        )
    }

    /// Get server bind address
    pub fn server_address(&self) -> String {
        format!("{}:{}", self.server.host, self.server.port)
    }

    /// Get metrics bind address
    pub fn metrics_address(&self) -> String {
        format!("{}:{}", self.server.host, self.metrics.port)
    }

    /// Get health bind address
    #[allow(dead_code)]
    pub fn health_address(&self) -> String {
        format!("{}:{}", self.server.host, self.health.port)
    }
}

impl Default for AggregatorConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 8080,
                tls_enabled: false,
                tls_cert_path: None,
                tls_key_path: None,
            },
            database: DatabaseConfig {
                host: "localhost".to_string(),
                port: 5432,
                user: "aggregator_user".to_string(),
                password: "password".to_string(),
                dbname: "bridge_aggregator".to_string(),
                max_connections: 20,
                ssl_mode: "prefer".to_string(),
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
                max_connections: 10,
                queue_name: "bridge_messages".to_string(),
                signature_ttl: 3600,
            },
            validators: ValidatorsConfig {
                required_signatures: 3,
                total_validators: 3,
                list: vec![],
            },
            security: SecurityConfig {
                api_key_required: true,
                rate_limit_per_minute: 100,
                signature_verification: true,
                message_expiry_seconds: 300,
            },
            logging: LoggingConfig {
                level: "info".to_string(),
                format: "json".to_string(),
            },
            metrics: MetricsConfig {
                enabled: true,
                port: 9090,
                path: "/metrics".to_string(),
            },
            health: HealthConfig {
                port: 8081,
                path: "/health".to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Removed unused imports

    fn create_test_config() -> AggregatorConfig {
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
                port: 5432,
                user: "test_user".to_string(),
                password: "test_password".to_string(),
                dbname: "test_db".to_string(),
                max_connections: 5,
                ssl_mode: "disable".to_string(),
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
                max_connections: 5,
                queue_name: "test_queue".to_string(),
                signature_ttl: 3600,
            },
            validators: ValidatorsConfig {
                required_signatures: 3,
                total_validators: 3,
                list: vec![
                    ValidatorConfigItem {
                        id: "validator_1".to_string(),
                        address: "0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4".to_string(),
                        public_key: "0x04f8f3b3e1e2d5c4a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4".to_string(),
                        stake_amount: "100000000000000000000000".to_string(),
                        active: true,
                    },
                    ValidatorConfigItem {
                        id: "validator_2".to_string(),
                        address: "0x8ba1f109551bD432803012645aac136c22C177e9".to_string(),
                        public_key: "0x04a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6".to_string(),
                        stake_amount: "100000000000000000000000".to_string(),
                        active: true,
                    },
                    ValidatorConfigItem {
                        id: "validator_3".to_string(),
                        address: "0x1aE0EA34a72D944a8C7603FfB3eC30a6669E454C".to_string(),
                        public_key: "0x04c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0".to_string(),
                        stake_amount: "100000000000000000000000".to_string(),
                        active: true,
                    },
                ],
            },
            security: SecurityConfig {
                api_key_required: true,
                rate_limit_per_minute: 100,
                signature_verification: true,
                message_expiry_seconds: 300,
            },
            logging: LoggingConfig {
                level: "info".to_string(),
                format: "json".to_string(),
            },
            metrics: MetricsConfig {
                enabled: true,
                port: 9090,
                path: "/metrics".to_string(),
            },
            health: HealthConfig {
                port: 8081,
                path: "/health".to_string(),
            },
        }
    }

    #[test]
    fn test_config_creation() {
        let config = create_test_config();
        
        assert_eq!(config.server.host, "127.0.0.1");
        assert_eq!(config.server.port, 8080);
        assert!(!config.server.tls_enabled);
        assert!(config.server.tls_cert_path.is_none());
        assert!(config.server.tls_key_path.is_none());
    }

    #[test]
    fn test_database_config() {
        let config = create_test_config();
        
        assert_eq!(config.database.host, "localhost");
        assert_eq!(config.database.port, 5432);
        assert_eq!(config.database.user, "test_user");
        assert_eq!(config.database.password, "test_password");
        assert_eq!(config.database.dbname, "test_db");
        assert_eq!(config.database.max_connections, 5);
        assert_eq!(config.database.ssl_mode, "disable");
    }

    #[test]
    fn test_redis_config() {
        let config = create_test_config();
        
        assert_eq!(config.redis.url, "redis://localhost:6379");
        assert_eq!(config.redis.max_connections, 5);
        assert_eq!(config.redis.queue_name, "test_queue");
        assert_eq!(config.redis.signature_ttl, 3600);
    }

    #[test]
    fn test_validators_config() {
        let config = create_test_config();
        
        assert_eq!(config.validators.required_signatures, 3);
        assert_eq!(config.validators.total_validators, 3);
        assert_eq!(config.validators.list.len(), 3);
        
        for validator in &config.validators.list {
            assert!(validator.active);
            assert!(!validator.stake_amount.is_empty());
            assert!(!validator.id.is_empty());
            assert!(!validator.address.is_empty());
            assert!(!validator.public_key.is_empty());
        }
    }

    #[test]
    fn test_security_config() {
        let config = create_test_config();
        
        assert!(config.security.api_key_required);
        assert_eq!(config.security.rate_limit_per_minute, 100);
        assert!(config.security.signature_verification);
        assert_eq!(config.security.message_expiry_seconds, 300);
    }

    #[test]
    fn test_logging_config() {
        let config = create_test_config();
        
        assert_eq!(config.logging.level, "info");
        assert_eq!(config.logging.format, "json");
    }

    #[test]
    fn test_metrics_config() {
        let config = create_test_config();
        
        assert!(config.metrics.enabled);
        assert_eq!(config.metrics.port, 9090);
        assert_eq!(config.metrics.path, "/metrics");
    }

    #[test]
    fn test_health_config() {
        let config = create_test_config();
        
        assert_eq!(config.health.port, 8081);
        assert_eq!(config.health.path, "/health");
    }

    #[test]
    fn test_default_config() {
        let config = AggregatorConfig::default();
        
        assert_eq!(config.server.host, "0.0.0.0");
        assert_eq!(config.server.port, 8080);
        assert!(!config.server.tls_enabled);
        
        assert_eq!(config.database.host, "localhost");
        assert_eq!(config.database.port, 5432);
        assert_eq!(config.database.user, "aggregator_user");
        assert_eq!(config.database.dbname, "bridge_aggregator");
        assert_eq!(config.database.max_connections, 20);
        assert_eq!(config.database.ssl_mode, "prefer");
        
        assert_eq!(config.redis.url, "redis://localhost:6379");
        assert_eq!(config.redis.max_connections, 10);
        assert_eq!(config.redis.queue_name, "bridge_messages");
        assert_eq!(config.redis.signature_ttl, 3600);
        
        assert_eq!(config.validators.required_signatures, 3);
        assert_eq!(config.validators.total_validators, 3);
        assert_eq!(config.validators.list.len(), 0);
        
        assert!(config.security.api_key_required);
        assert_eq!(config.security.rate_limit_per_minute, 100);
        assert!(config.security.signature_verification);
        assert_eq!(config.security.message_expiry_seconds, 300);
        
        assert_eq!(config.logging.level, "info");
        assert_eq!(config.logging.format, "json");
        
        assert!(config.metrics.enabled);
        assert_eq!(config.metrics.port, 9090);
        assert_eq!(config.metrics.path, "/metrics");
        
        assert_eq!(config.health.port, 8081);
        assert_eq!(config.health.path, "/health");
    }

    #[test]
    fn test_server_config_with_tls() {
        let mut config = create_test_config();
        config.server.tls_enabled = true;
        config.server.tls_cert_path = Some("/path/to/cert.pem".to_string());
        config.server.tls_key_path = Some("/path/to/key.pem".to_string());
        
        assert!(config.server.tls_enabled);
        assert_eq!(config.server.tls_cert_path, Some("/path/to/cert.pem".to_string()));
        assert_eq!(config.server.tls_key_path, Some("/path/to/key.pem".to_string()));
    }

    #[test]
    fn test_validator_config_individual() {
        let validator = ValidatorConfigItem {
            id: "test_validator".to_string(),
            address: "0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4".to_string(),
            public_key: "0x04test_public_key".to_string(),
            stake_amount: "50000000000000000000000".to_string(),
            active: false,
        };
        
        assert_eq!(validator.id, "test_validator");
        assert_eq!(validator.address, "0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4");
        assert_eq!(validator.public_key, "0x04test_public_key");
        assert_eq!(validator.stake_amount, "50000000000000000000000");
        assert!(!validator.active);
    }

    #[test]
    fn test_database_config_ssl_modes() {
        let mut config = create_test_config();
        
        // Test different SSL modes
        config.database.ssl_mode = "require".to_string();
        assert_eq!(config.database.ssl_mode, "require");
        
        config.database.ssl_mode = "prefer".to_string();
        assert_eq!(config.database.ssl_mode, "prefer");
        
        config.database.ssl_mode = "disable".to_string();
        assert_eq!(config.database.ssl_mode, "disable");
    }

    #[test]
    fn test_redis_config_different_urls() {
        let mut config = create_test_config();
        
        // Test different Redis URLs
        config.redis.url = "redis://user:pass@redis.example.com:6380/1".to_string();
        assert_eq!(config.redis.url, "redis://user:pass@redis.example.com:6380/1");
        
        config.redis.url = "rediss://secure.redis.com:6380".to_string();
        assert_eq!(config.redis.url, "rediss://secure.redis.com:6380");
    }

    #[test]
    fn test_logging_config_levels() {
        let mut config = create_test_config();
        
        // Test different log levels
        config.logging.level = "debug".to_string();
        assert_eq!(config.logging.level, "debug");
        
        config.logging.level = "warn".to_string();
        assert_eq!(config.logging.level, "warn");
        
        config.logging.level = "error".to_string();
        assert_eq!(config.logging.level, "error");
    }

    #[test]
    fn test_logging_config_formats() {
        let mut config = create_test_config();
        
        // Test different log formats
        config.logging.format = "plain".to_string();
        assert_eq!(config.logging.format, "plain");
        
        config.logging.format = "json".to_string();
        assert_eq!(config.logging.format, "json");
    }

    #[test]
    fn test_security_config_variations() {
        let mut config = create_test_config();
        
        // Test with API key disabled
        config.security.api_key_required = false;
        assert!(!config.security.api_key_required);
        
        // Test with signature verification disabled
        config.security.signature_verification = false;
        assert!(!config.security.signature_verification);
        
        // Test different rate limits
        config.security.rate_limit_per_minute = 1000;
        assert_eq!(config.security.rate_limit_per_minute, 1000);
        
        // Test different message expiry
        config.security.message_expiry_seconds = 600;
        assert_eq!(config.security.message_expiry_seconds, 600);
    }

    #[test]
    fn test_metrics_config_disabled() {
        let mut config = create_test_config();
        config.metrics.enabled = false;
        
        assert!(!config.metrics.enabled);
        assert_eq!(config.metrics.port, 9090);
        assert_eq!(config.metrics.path, "/metrics");
    }

    #[test]
    fn test_validators_config_different_thresholds() {
        let mut config = create_test_config();
        
        // Test 2/3 threshold
        config.validators.required_signatures = 2;
        config.validators.total_validators = 3;
        assert_eq!(config.validators.required_signatures, 2);
        assert_eq!(config.validators.total_validators, 3);
        
        // Test 5/7 threshold
        config.validators.required_signatures = 5;
        config.validators.total_validators = 7;
        assert_eq!(config.validators.required_signatures, 5);
        assert_eq!(config.validators.total_validators, 7);
    }

    #[test]
    fn test_config_consistency_checks() {
        let config = create_test_config();
        
        // Required signatures should not exceed total validators
        assert!(config.validators.required_signatures <= config.validators.total_validators);
        
        // Required signatures should be positive
        assert!(config.validators.required_signatures > 0);
        
        // Total validators should be positive
        assert!(config.validators.total_validators > 0);
        
        // Rate limit should be positive
        assert!(config.security.rate_limit_per_minute > 0);
        
        // Message expiry should be positive
        assert!(config.security.message_expiry_seconds > 0);
        
        // Signature TTL should be positive
        assert!(config.redis.signature_ttl > 0);
        
        // Max connections should be positive
        assert!(config.database.max_connections > 0);
        assert!(config.redis.max_connections > 0);
        
        // Ports should be valid (> 0, u16 max is automatically enforced)
        assert!(config.server.port > 0);
        assert!(config.database.port > 0);
        assert!(config.metrics.port > 0);
        assert!(config.health.port > 0);
    }
}
