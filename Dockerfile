# Multi-stage build for Hypertensor Bridge Aggregator
FROM rust:1.75-slim AS builder

# Install dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    libpq-dev \
    && rm -rf /var/lib/apt/lists/*

# Create app directory
WORKDIR /app

# Copy manifests
COPY Cargo.toml Cargo.lock ./

# Create a dummy main.rs to build dependencies
RUN mkdir src && echo "fn main() {}" > src/main.rs

# Build dependencies (this will be cached if Cargo.toml doesn't change)
RUN cargo build --release
RUN rm src/main.rs

# Copy source code
COPY src ./src
COPY migrations ./migrations
COPY config ./config

# Build the actual application
RUN touch src/main.rs && \
    cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    libpq5 \
    && rm -rf /var/lib/apt/lists/*

# Create app user
RUN useradd -m -u 1001 aggregator

# Create app directory
WORKDIR /app

# Copy binary from builder stage
COPY --from=builder /app/target/release/hypertensor-bridge-aggregator /usr/local/bin/
COPY --from=builder /app/config ./config
COPY --from=builder /app/migrations ./migrations

# Set ownership
RUN chown -R aggregator:aggregator /app

# Switch to app user
USER aggregator

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8081/health || exit 1

# Expose ports
EXPOSE 8080 8081 9090

# Default command
CMD ["hypertensor-bridge-aggregator", "--config", "config/aggregator.toml"]
