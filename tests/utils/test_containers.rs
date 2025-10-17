// Test container management for PostgreSQL and Redis

use testcontainers::{clients, core::WaitFor, Container, GenericImage};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Test environment managing PostgreSQL and Redis containers
pub struct TestEnvironment<'d> {
    pub postgres: Container<'d, GenericImage>,
    pub redis: Container<'d, GenericImage>,
    pub postgres_port: u16,
    pub redis_port: u16,
}

impl<'d> TestEnvironment<'d> {
    /// Create a new test environment with fresh containers
    pub fn new(docker: &'d clients::Cli) -> Result<Self, BoxError> {
        // Start PostgreSQL container
        let postgres_image = GenericImage::new("postgres", "15")
            .with_wait_for(WaitFor::message_on_stderr("database system is ready to accept connections"))
            .with_env_var("POSTGRES_PASSWORD", "postgres")
            .with_env_var("POSTGRES_USER", "postgres")
            .with_env_var("POSTGRES_DB", "postgres");
        
        let postgres = docker.run(postgres_image);
        let postgres_port = postgres.get_host_port_ipv4(5432);

        // Start Redis container
        let redis_image = GenericImage::new("redis", "7")
            .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"));
            
        let redis = docker.run(redis_image);
        let redis_port = redis.get_host_port_ipv4(6379);

        Ok(TestEnvironment {
            postgres,
            redis,
            postgres_port,
            redis_port,
        })
    }

    /// Get PostgreSQL connection string
    pub fn postgres_url(&self) -> String {
        format!(
            "postgresql://postgres:postgres@localhost:{}/postgres",
            self.postgres_port
        )
    }

    /// Get Redis connection string
    pub fn redis_url(&self) -> String {
        format!("redis://localhost:{}", self.redis_port)
    }

    /// Get database configuration
    pub fn database_config(&self) -> hypertensor_bridge_aggregator::config::DatabaseConfig {
        hypertensor_bridge_aggregator::config::DatabaseConfig {
            host: "localhost".to_string(),
            port: self.postgres_port,
            user: "postgres".to_string(),
            password: "postgres".to_string(),
            dbname: "postgres".to_string(),
            max_connections: 10,
            ssl_mode: "disable".to_string(),
        }
    }

    /// Get Redis configuration
    pub fn redis_config(&self) -> hypertensor_bridge_aggregator::config::RedisConfig {
        hypertensor_bridge_aggregator::config::RedisConfig {
            url: self.redis_url(),
            max_connections: 5,
            queue_name: "test_bridge_messages".to_string(),
            signature_ttl: 3600,
        }
    }

    /// Initialize database schema
    pub async fn initialize_database(&self) -> Result<(), BoxError> {
        let config = self.database_config();
        let db = hypertensor_bridge_aggregator::database::Database::new(&config).await?;
        db.initialize_schema().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_environment_creation() {
        let docker = clients::Cli::default();
        let env = TestEnvironment::new(&docker).unwrap();

        // Verify PostgreSQL is accessible
        assert!(env.postgres_port > 0);
        assert!(env.postgres_url().contains(&format!(":{}", env.postgres_port)));

        // Verify Redis is accessible
        assert!(env.redis_port > 0);
        assert!(env.redis_url().contains(&format!(":{}", env.redis_port)));
    }

    #[tokio::test]
    async fn test_database_initialization() {
        let docker = clients::Cli::default();
        let env = TestEnvironment::new(&docker).unwrap();

        // Should be able to initialize schema
        let result = env.initialize_database().await;
        assert!(result.is_ok());
    }
}

