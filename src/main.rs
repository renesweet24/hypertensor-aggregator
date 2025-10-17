mod aggregator;
mod api;
mod config;
mod database;
mod message_queue;
mod monitoring;
mod signature_verifier;
mod types;

use crate::aggregator::MessageAggregator;
use crate::api::{create_router, load_api_keys, AppState};
use crate::config::AggregatorConfig;
use crate::monitoring::{PrometheusMetrics, MonitoringService, CleanupService, start_metrics_server};
use clap::{Arg, Command};
use std::sync::Arc;
use tracing::{info, error, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Parse command line arguments
    let matches = Command::new("hypertensor-bridge-aggregator")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Hypertensor Bridge Message Aggregator")
        .arg(
            Arg::new("config")
                .short('c')
                .long("config")
                .value_name("FILE")
                .help("Configuration file path")
                .default_value("config/aggregator.toml")
        )
        .arg(
            Arg::new("init-db")
                .long("init-db")
                .help("Initialize database schema")
                .action(clap::ArgAction::SetTrue)
        )
        .get_matches();

    // Load configuration
    let config_path = matches.get_one::<String>("config").unwrap();
    let config = if std::path::Path::new(config_path).exists() {
        info!("Loading configuration from file: {}", config_path);
        AggregatorConfig::load_from_file(config_path)?
    } else {
        warn!("Configuration file not found, loading from environment variables");
        AggregatorConfig::load_from_env()?
    };

    // Initialize logging
    initialize_logging(&config)?;
    
    info!("Starting Hypertensor Bridge Aggregator v{}", env!("CARGO_PKG_VERSION"));
    info!("Configuration loaded: {} validators, {} required signatures", 
          config.validators.total_validators, config.validators.required_signatures);

    // Initialize aggregator
    let aggregator = Arc::new(MessageAggregator::new(config.clone()).await?);
    
    // Initialize database schema if requested
    if matches.get_flag("init-db") {
        info!("Initializing database schema...");
        // We need to access the database directly for initialization
        let database = crate::database::Database::new(&config.database).await?;
        database.initialize_schema().await?;
        info!("Database schema initialized successfully");
        return Ok(());
    }

    // Health check on startup
    let health = aggregator.health_check().await?;
    if !health.database_connected {
        error!("Database health check failed - cannot start");
        return Err("Database connection failed".into());
    }
    if !health.redis_connected {
        error!("Redis health check failed - cannot start");
        return Err("Redis connection failed".into());
    }
    info!("Health check passed: DB connected, Redis connected, {} active validators", 
          health.active_validators);

    // Initialize metrics
    let metrics = if config.metrics.enabled {
        info!("Initializing Prometheus metrics");
        Some(Arc::new(PrometheusMetrics::new()?))
    } else {
        None
    };

    // Load API keys
    let api_keys = load_api_keys();
    
    // Create application state
    let app_state = AppState {
        aggregator: aggregator.clone(),
        api_keys,
    };

    // Start background services
    let mut handles = Vec::new();

    // Start monitoring service
    if let Some(metrics_ref) = &metrics {
        let monitoring_service = MonitoringService::new(
            aggregator.clone(),
            metrics_ref.clone(),
            30, // Update every 30 seconds
        );
        
        let monitoring_handle = tokio::spawn(async move {
            monitoring_service.start().await;
        });
        handles.push(monitoring_handle);
    }

    // Start metrics server
    if config.metrics.enabled {
        if let Some(metrics_ref) = &metrics {
            let metrics_addr = config.metrics_address();
            let metrics_path = config.metrics.path.clone();
            let metrics_clone = metrics_ref.clone();
            
            let metrics_handle = tokio::spawn(async move {
                if let Err(e) = start_metrics_server(metrics_clone, metrics_addr, metrics_path).await {
                    error!("Metrics server failed: {}", e);
                }
            });
            handles.push(metrics_handle);
        }
    }

    // Start cleanup service
    let cleanup_service = CleanupService::new(aggregator.clone(), 6); // Cleanup every 6 hours
    let cleanup_handle = tokio::spawn(async move {
        cleanup_service.start().await;
    });
    handles.push(cleanup_handle);

    // Start main API server
    let app = create_router(app_state);
    let listener = tokio::net::TcpListener::bind(&config.server_address()).await?;
    
    info!("Aggregator API server starting on {}", config.server_address());
    
    // Start the server
    let server_handle = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            error!("Server error: {}", e);
        }
    });

    // Wait for shutdown signal
    tokio::select! {
        _ = shutdown_signal() => {
            info!("Shutdown signal received, stopping services...");
        }
        result = server_handle => {
            if let Err(e) = result {
                error!("Server task failed: {}", e);
            }
        }
    }

    // Cancel background tasks
    for handle in handles {
        handle.abort();
    }

    info!("Hypertensor Bridge Aggregator shut down successfully");
    Ok(())
}

/// Initialize logging based on configuration
fn initialize_logging(config: &AggregatorConfig) -> Result<(), Box<dyn std::error::Error>> {
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&config.logging.level));

    let subscriber = tracing_subscriber::registry()
        .with(env_filter);

    match config.logging.format.as_str() {
        "json" => {
            subscriber
                .with(tracing_subscriber::fmt::layer().json())
                .init();
        }
        _ => {
            subscriber
                .with(tracing_subscriber::fmt::layer())
                .init();
        }
    }

    Ok(())
}

/// Wait for shutdown signal
async fn shutdown_signal() {
    use tokio::signal;

    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("Failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("Failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_loading() {
        // Test that we can load default configuration
        let config = AggregatorConfig::default();
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.validators.required_signatures, 3);
    }
}
