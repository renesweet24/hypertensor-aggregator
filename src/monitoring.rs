use crate::aggregator::MessageAggregator;
use crate::types::AggregatorError;
use prometheus::{Counter, Gauge, Histogram, Registry, Encoder, TextEncoder};
use std::sync::Arc;
use tokio::time::{interval, Duration};
use tracing::{info, error};

/// Prometheus metrics for the aggregator
pub struct PrometheusMetrics {
    // Counters
    #[allow(dead_code)]
    signatures_received_total: Counter,
    #[allow(dead_code)]
    signatures_verified_total: Counter,
    #[allow(dead_code)]
    signatures_rejected_total: Counter,
    #[allow(dead_code)]
    messages_completed_total: Counter,
    #[allow(dead_code)]
    messages_failed_total: Counter,
    
    // Gauges
    #[allow(dead_code)]
    active_validators: Gauge,
    #[allow(dead_code)]
    pending_events: Gauge,
    #[allow(dead_code)]
    queue_size: Gauge,
    #[allow(dead_code)]
    database_connections: Gauge,
    #[allow(dead_code)]
    redis_connections: Gauge,
    
    // Histograms
    #[allow(dead_code)]
    signature_processing_duration: Histogram,
    #[allow(dead_code)]
    message_processing_duration: Histogram,
    
    registry: Registry,
}

impl PrometheusMetrics {
    /// Create new Prometheus metrics
    pub fn new() -> Result<Self, AggregatorError> {
        let registry = Registry::new();

        // Create counters
        let signatures_received_total = Counter::new(
            "aggregator_signatures_received_total",
            "Total number of signatures received from validators"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create counter: {}", e)))?;

        let signatures_verified_total = Counter::new(
            "aggregator_signatures_verified_total",
            "Total number of signatures successfully verified"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create counter: {}", e)))?;

        let signatures_rejected_total = Counter::new(
            "aggregator_signatures_rejected_total",
            "Total number of signatures rejected"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create counter: {}", e)))?;

        let messages_completed_total = Counter::new(
            "aggregator_messages_completed_total",
            "Total number of bridge messages completed and sent to relayers"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create counter: {}", e)))?;

        let messages_failed_total = Counter::new(
            "aggregator_messages_failed_total",
            "Total number of bridge messages that failed processing"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create counter: {}", e)))?;

        // Create gauges
        let active_validators = Gauge::new(
            "aggregator_active_validators",
            "Number of currently active validators"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create gauge: {}", e)))?;

        let pending_events = Gauge::new(
            "aggregator_pending_events",
            "Number of bridge events currently pending signature collection"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create gauge: {}", e)))?;

        let queue_size = Gauge::new(
            "aggregator_queue_size",
            "Current size of the message queue for relayers"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create gauge: {}", e)))?;

        let database_connections = Gauge::new(
            "aggregator_database_connections",
            "Number of active database connections"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create gauge: {}", e)))?;

        let redis_connections = Gauge::new(
            "aggregator_redis_connections",
            "Number of active Redis connections"
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create gauge: {}", e)))?;

        // Create histograms
        let signature_processing_duration = Histogram::with_opts(
            prometheus::HistogramOpts::new(
                "aggregator_signature_processing_duration_seconds",
                "Time spent processing validator signatures"
            ).buckets(vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0])
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create histogram: {}", e)))?;

        let message_processing_duration = Histogram::with_opts(
            prometheus::HistogramOpts::new(
                "aggregator_message_processing_duration_seconds",
                "Time spent processing complete bridge messages"
            ).buckets(vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0])
        ).map_err(|e| AggregatorError::Internal(format!("Failed to create histogram: {}", e)))?;

        // Register all metrics
        registry.register(Box::new(signatures_received_total.clone()))?;
        registry.register(Box::new(signatures_verified_total.clone()))?;
        registry.register(Box::new(signatures_rejected_total.clone()))?;
        registry.register(Box::new(messages_completed_total.clone()))?;
        registry.register(Box::new(messages_failed_total.clone()))?;
        registry.register(Box::new(active_validators.clone()))?;
        registry.register(Box::new(pending_events.clone()))?;
        registry.register(Box::new(queue_size.clone()))?;
        registry.register(Box::new(database_connections.clone()))?;
        registry.register(Box::new(redis_connections.clone()))?;
        registry.register(Box::new(signature_processing_duration.clone()))?;
        registry.register(Box::new(message_processing_duration.clone()))?;

        Ok(Self {
            signatures_received_total,
            signatures_verified_total,
            signatures_rejected_total,
            messages_completed_total,
            messages_failed_total,
            active_validators,
            pending_events,
            queue_size,
            database_connections,
            redis_connections,
            signature_processing_duration,
            message_processing_duration,
            registry,
        })
    }

    /// Update metrics from aggregator stats
    pub async fn update_from_aggregator(&self, aggregator: &Arc<MessageAggregator>) -> Result<(), AggregatorError> {
        // Get aggregator metrics
        let _metrics = aggregator.get_metrics().await;
        let stats = aggregator.get_stats().await?;
        let health = aggregator.health_check().await?;

        // Update counters (we need to track previous values to increment correctly)
        // For now, we'll set the absolute values
        // In production, you'd want to track deltas properly

        // Update gauges
        self.active_validators.set(health.active_validators as f64);
        self.pending_events.set(health.pending_events as f64);
        self.queue_size.set(stats.queue_size as f64);

        Ok(())
    }

    /// Get metrics in Prometheus format
    pub fn get_prometheus_metrics(&self) -> Result<String, AggregatorError> {
        let encoder = TextEncoder::new();
        let metric_families = self.registry.gather();
        
        let mut buffer = Vec::new();
        encoder.encode(&metric_families, &mut buffer)
            .map_err(|e| AggregatorError::Internal(format!("Failed to encode metrics: {}", e)))?;

        String::from_utf8(buffer)
            .map_err(|e| AggregatorError::Internal(format!("Failed to convert metrics to string: {}", e)))
    }

    /// Record signature processing time
    #[allow(dead_code)]
    pub fn record_signature_processing_time(&self, duration: Duration) {
        self.signature_processing_duration.observe(duration.as_secs_f64());
    }

    /// Record message processing time
    #[allow(dead_code)]
    pub fn record_message_processing_time(&self, duration: Duration) {
        self.message_processing_duration.observe(duration.as_secs_f64());
    }

    /// Increment signature counters
    #[allow(dead_code)]
    pub fn increment_signatures_received(&self) {
        self.signatures_received_total.inc();
    }

    #[allow(dead_code)]
    pub fn increment_signatures_verified(&self) {
        self.signatures_verified_total.inc();
    }

    #[allow(dead_code)]
    pub fn increment_signatures_rejected(&self) {
        self.signatures_rejected_total.inc();
    }

    #[allow(dead_code)]
    pub fn increment_messages_completed(&self) {
        self.messages_completed_total.inc();
    }

    #[allow(dead_code)]
    pub fn increment_messages_failed(&self) {
        self.messages_failed_total.inc();
    }
}

/// Monitoring service that periodically updates metrics
pub struct MonitoringService {
    aggregator: Arc<MessageAggregator>,
    metrics: Arc<PrometheusMetrics>,
    update_interval: Duration,
}

impl MonitoringService {
    /// Create a new monitoring service
    pub fn new(
        aggregator: Arc<MessageAggregator>,
        metrics: Arc<PrometheusMetrics>,
        update_interval_seconds: u64,
    ) -> Self {
        Self {
            aggregator,
            metrics,
            update_interval: Duration::from_secs(update_interval_seconds),
        }
    }

    /// Start the monitoring service
    pub async fn start(&self) {
        info!("Starting monitoring service with {}s update interval", 
               self.update_interval.as_secs());

        let mut interval = interval(self.update_interval);

        loop {
            interval.tick().await;

            if let Err(e) = self.update_metrics().await {
                error!("Failed to update metrics: {}", e);
            }
        }
    }

    /// Update all metrics
    async fn update_metrics(&self) -> Result<(), AggregatorError> {
        self.metrics.update_from_aggregator(&self.aggregator).await?;
        Ok(())
    }
}

/// Metrics HTTP server
pub async fn start_metrics_server(
    metrics: Arc<PrometheusMetrics>,
    bind_address: String,
    metrics_path: String,
) -> Result<(), AggregatorError> {
    use axum::{
        extract::State,
        http::StatusCode,
        response::Response,
        routing::get,
        Router,
    };

    async fn metrics_handler(
        State(metrics): State<Arc<PrometheusMetrics>>,
    ) -> Result<Response, StatusCode> {
        match metrics.get_prometheus_metrics() {
            Ok(metrics_text) => {
                Ok(Response::builder()
                    .header("Content-Type", "text/plain; version=0.0.4")
                    .body(metrics_text.into())
                    .unwrap())
            }
            Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
        }
    }

    let app = Router::new()
        .route(&metrics_path, get(metrics_handler))
        .with_state(metrics);

    let listener = tokio::net::TcpListener::bind(&bind_address).await
        .map_err(|e| AggregatorError::Internal(format!("Failed to bind metrics server: {}", e)))?;

    info!("Metrics server starting on {}{}", bind_address, metrics_path);

    axum::serve(listener, app).await
        .map_err(|e| AggregatorError::Internal(format!("Metrics server error: {}", e)))?;

    Ok(())
}

/// Cleanup service that periodically removes old data
pub struct CleanupService {
    aggregator: Arc<MessageAggregator>,
    cleanup_interval: Duration,
}

impl CleanupService {
    /// Create a new cleanup service
    pub fn new(aggregator: Arc<MessageAggregator>, cleanup_interval_hours: u64) -> Self {
        Self {
            aggregator,
            cleanup_interval: Duration::from_secs(cleanup_interval_hours * 3600),
        }
    }

    /// Start the cleanup service
    pub async fn start(&self) {
        info!("Starting cleanup service with {}h interval", 
               self.cleanup_interval.as_secs() / 3600);

        let mut interval = interval(self.cleanup_interval);

        loop {
            interval.tick().await;

            match self.aggregator.cleanup_expired().await {
                Ok(result) => {
                    if result.total_cleaned() > 0 {
                        info!("Cleanup completed: {} total records cleaned", result.total_cleaned());
                    }
                }
                Err(e) => {
                    error!("Cleanup failed: {}", e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prometheus_metrics_creation() {
        let metrics = PrometheusMetrics::new();
        assert!(metrics.is_ok());
    }

    #[test]
    fn test_metrics_formatting() {
        let metrics = PrometheusMetrics::new().unwrap();
        let prometheus_output = metrics.get_prometheus_metrics();
        assert!(prometheus_output.is_ok());
        
        let output = prometheus_output.unwrap();
        assert!(output.contains("aggregator_signatures_received_total"));
        assert!(output.contains("aggregator_active_validators"));
    }
}
