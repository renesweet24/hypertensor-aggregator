# Hypertensor Bridge Aggregator

A secure, high-performance message aggregator for the Hypertensor bridge validator network. The aggregator collects and verifies signatures from multiple validators, then publishes ready-to-relay messages to the relayer network.

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    VALIDATOR NETWORK                        │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐        │
│  │ Validator 1 │  │ Validator 2 │  │ Validator 3 │        │
│  │ (Your Node) │  │ (Adam Node) │  │ (Sean Node) │        │
│  └──────┬──────┘  └──────┬──────┘  └──────┬──────┘        │
│         │                │                │               │
│         └────────────────┼────────────────┘               │
│                          │                                │
│                          ▼                                │
│  ┌─────────────────────────────────────────────────────┐  │
│  │              MESSAGE AGGREGATOR                     │  │
│  │  ┌─────────────────────────────────────────────┐   │  │
│  │  │  Signature Collection & Verification        │   │  │
│  │  │  - Cryptographic verification               │   │  │
│  │  │  - Threshold consensus (3/3)                │   │  │
│  │  │  - Anti-replay protection                   │   │  │
│  │  └─────────────────────────────────────────────┘   │  │
│  └─────────────────────────┬───────────────────────────┘  │
└─────────────────────────────┼───────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                     MESSAGE QUEUE                          │
│  ┌─────────────────────────────────────────────────────┐   │
│  │  Ready-to-Relay Messages (3/3 Signatures)          │   │
│  └─────────────────────────────────────────────────────┘   │
└─────────────────────────────┬───────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                    RELAYER NETWORK                         │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐        │
│  │  Relayer 1  │  │  Relayer 2  │  │  Relayer 3  │        │
│  │ (Compete)   │  │ (Compete)   │  │ (Compete)   │        │
│  └─────────────┘  └─────────────┘  └─────────────┘        │
└─────────────────────────────────────────────────────────────┘
```

## Features

- **Secure Signature Verification**: Cryptographic verification of validator signatures
- **Threshold Consensus**: Requires 3/3 validator signatures before relaying
- **Anti-Replay Protection**: Prevents duplicate and expired signatures
- **Rate Limiting**: Protects against spam and DoS attacks
- **High Availability**: PostgreSQL + Redis for reliable persistence
- **Monitoring & Metrics**: Prometheus metrics with Grafana dashboards
- **RESTful API**: Clean HTTP API for validator communication
- **Health Checks**: Comprehensive health monitoring
- **Auto-Cleanup**: Automatic cleanup of expired data

## Quick Start

### 1. Clone and Setup

```bash
git clone <repository-url>
cd hypertensor-bridge-aggregator
```

### 2. Configuration

Copy the example configuration:

```bash
cp config/aggregator.example.toml config/aggregator.toml
```

Edit the configuration with your validator details:

```toml
[validators]
required_signatures = 3
total_validators = 3

[[validators.list]]
id = "validator_1"
address = "0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4"
public_key = "0x04..."
stake_amount = "100000000000000000000000"
active = true
```

### 3. Database Setup

Start PostgreSQL and Redis:

```bash
docker-compose up -d postgres redis
```

Initialize the database schema:

```bash
cargo run -- --init-db
```

### 4. Start the Aggregator

```bash
# Development
cargo run

# Production with Docker
docker-compose up -d
```

## API Endpoints

### Submit Validator Signature

```http
POST /submit_signature
Content-Type: application/json

{
  "validator_signature": {
    "id": "uuid-v4",
    "validator_id": "validator_1",
    "validator_address": "0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4",
    "signature": "0x...",
    "event_hash": "0x...",
    "message_hash": "0x...",
    "chain_id": 1,
    "timestamp": "2024-01-01T00:00:00Z",
    "signature_data": {
      "bridge_event": {...},
      "nonce": 1,
      "expiry": "2024-01-01T01:00:00Z"
    }
  },
  "api_key": "validator_1_secure_key"
}
```

### Health Check

```http
GET /health
```

Response:
```json
{
  "status": "healthy",
  "version": "0.1.0",
  "timestamp": "2024-01-01T00:00:00Z",
  "database_connected": true,
  "redis_connected": true,
  "active_validators": 3,
  "pending_messages": 0
}
```

### Metrics

```http
GET /metrics
```

Returns Prometheus-formatted metrics.

### Statistics

```http
GET /stats
```

Response:
```json
{
  "signatures": {
    "received": 150,
    "verified": 148,
    "rejected": 2
  },
  "messages": {
    "completed": 49,
    "failed": 1,
    "pending": 0,
    "queue_size": 0
  },
  "database": {
    "total_signatures": 148,
    "verified_signatures": 148,
    "messages_collecting": 0,
    "messages_ready_for_relay": 0,
    "active_validators": 3
  }
}
```

## Configuration

### Environment Variables

```bash
# Database
DATABASE_HOST=localhost
DATABASE_PORT=5432
DATABASE_USER=aggregator_user
DATABASE_PASSWORD=secure_password
DATABASE_NAME=bridge_aggregator

# Redis
REDIS_URL=redis://localhost:6379
REDIS_QUEUE_NAME=bridge_messages

# API Keys
VALIDATOR_1_API_KEY=your_secure_key_1
VALIDATOR_2_API_KEY=your_secure_key_2
VALIDATOR_3_API_KEY=your_secure_key_3

# Security
RATE_LIMIT_PER_MINUTE=100
MESSAGE_EXPIRY_SECONDS=300
```

### Validator Configuration

Each validator must be configured with:

- **ID**: Unique identifier
- **Address**: Ethereum address for signature verification
- **Public Key**: For additional verification (future use)
- **Stake Amount**: Economic security stake
- **Active**: Whether the validator is currently active

## Deployment

### Docker Compose (Recommended)

```bash
# Start all services
docker-compose up -d

# View logs
docker-compose logs -f aggregator

# Stop services
docker-compose down
```

### Production Deployment

1. **Security**: Change all default API keys and passwords
2. **TLS**: Enable TLS certificates for production
3. **Monitoring**: Set up Prometheus alerting
4. **Backup**: Configure PostgreSQL backups
5. **Scaling**: Use load balancers for high availability

### Kubernetes

See `k8s/` directory for Kubernetes manifests.

## Monitoring

### Prometheus Metrics

Key metrics exported:

- `aggregator_signatures_received_total`: Total signatures received
- `aggregator_signatures_verified_total`: Total signatures verified
- `aggregator_signatures_rejected_total`: Total signatures rejected
- `aggregator_messages_completed_total`: Total messages ready for relay
- `aggregator_active_validators`: Number of active validators
- `aggregator_pending_events`: Number of pending events
- `aggregator_queue_size`: Current message queue size

### Grafana Dashboard

Import the provided dashboard from `docker/grafana/dashboards/` for:

- Signature processing rates
- Validator activity monitoring
- Queue metrics and latency
- Error rates and alerts

## Security Considerations

### Validator Authentication

- Each validator requires a unique API key
- API keys should be rotated regularly
- Rate limiting prevents abuse

### Signature Verification

- Full cryptographic verification of ECDSA signatures
- Message hash validation prevents tampering
- Timestamp validation prevents replay attacks
- Nonce validation prevents duplicate processing

### Infrastructure Security

- Database connections use TLS
- API endpoints support TLS termination
- No private keys stored in aggregator
- Minimal attack surface

## Troubleshooting

### Common Issues

1. **Database Connection Failed**
   ```bash
   # Check PostgreSQL is running
   docker-compose logs postgres
   
   # Test connection
   psql -h localhost -U aggregator_user -d bridge_aggregator
   ```

2. **Redis Connection Failed**
   ```bash
   # Check Redis is running
   docker-compose logs redis
   
   # Test connection
   redis-cli -h localhost ping
   ```

3. **Signature Verification Failed**
   - Check validator address is correct
   - Verify message hash calculation
   - Ensure signature format is correct
   - Check timestamp and expiry

4. **Rate Limiting**
   - Increase rate limits in configuration
   - Check validator is using correct API key
   - Monitor for unusual traffic patterns

### Logs

```bash
# View aggregator logs
docker-compose logs -f aggregator

# Enable debug logging
RUST_LOG=debug docker-compose up aggregator
```

## Development

### Building

```bash
# Debug build
cargo build

# Release build
cargo build --release

# Run tests
cargo test
```

### Database Migrations

```bash
# Run migrations
cargo run -- --init-db

# Add new migration
# Create new file in migrations/ directory
```

### API Testing

```bash
# Health check
curl http://localhost:8081/health

# Submit test signature (requires valid signature)
curl -X POST http://localhost:8080/submit_signature \
  -H "Content-Type: application/json" \
  -d @test_signature.json
```

## Contributing

1. Fork the repository
2. Create a feature branch
3. Add tests for new functionality
4. Ensure all tests pass
5. Submit a pull request

## License

[License information]

## Support

For issues and questions:
- Create an issue in the repository
- Check existing documentation
- Review logs for error details
