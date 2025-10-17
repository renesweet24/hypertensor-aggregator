-- Hypertensor Bridge Aggregator Database Schema

-- Create extension for UUID generation
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

-- Validators table
CREATE TABLE validators (
    id VARCHAR(255) PRIMARY KEY,
    address VARCHAR(42) UNIQUE NOT NULL,
    public_key TEXT NOT NULL,
    stake_amount NUMERIC(78, 0) NOT NULL, -- U256 max value
    active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Bridge events table
CREATE TABLE bridge_events (
    event_hash VARCHAR(66) PRIMARY KEY, -- 0x + 64 hex chars
    tx_hash VARCHAR(66) NOT NULL,
    source_chain BIGINT NOT NULL,
    dest_chain BIGINT NOT NULL,
    bridge_type VARCHAR(50) NOT NULL,
    event_data JSONB NOT NULL,
    block_number BIGINT NOT NULL,
    timestamp TIMESTAMP WITH TIME ZONE NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW()
);

-- Validator signatures table
CREATE TABLE validator_signatures (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    event_hash VARCHAR(66) NOT NULL REFERENCES bridge_events(event_hash),
    validator_id VARCHAR(255) NOT NULL REFERENCES validators(id),
    validator_address VARCHAR(42) NOT NULL,
    signature TEXT NOT NULL,
    message_hash VARCHAR(66) NOT NULL,
    chain_id BIGINT NOT NULL,
    signature_data JSONB NOT NULL,
    verified BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    UNIQUE(event_hash, validator_id) -- Prevent duplicate signatures per event
);

-- Bridge messages table (aggregated signatures ready for relay)
CREATE TABLE bridge_messages (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    event_hash VARCHAR(66) UNIQUE NOT NULL REFERENCES bridge_events(event_hash),
    signatures_required INTEGER NOT NULL,
    signatures_collected INTEGER NOT NULL DEFAULT 0,
    status VARCHAR(50) NOT NULL DEFAULT 'collecting',
    created_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    updated_at TIMESTAMP WITH TIME ZONE DEFAULT NOW(),
    completed_at TIMESTAMP WITH TIME ZONE,
    relayed_at TIMESTAMP WITH TIME ZONE,
    relayed_tx_hash VARCHAR(66),
    relayer_address VARCHAR(42)
);

-- Indexes for performance
CREATE INDEX idx_validator_signatures_event_hash ON validator_signatures(event_hash);
CREATE INDEX idx_validator_signatures_validator_id ON validator_signatures(validator_id);
CREATE INDEX idx_validator_signatures_created_at ON validator_signatures(created_at);
CREATE INDEX idx_bridge_events_source_chain ON bridge_events(source_chain);
CREATE INDEX idx_bridge_events_dest_chain ON bridge_events(dest_chain);
CREATE INDEX idx_bridge_events_timestamp ON bridge_events(timestamp);
CREATE INDEX idx_bridge_messages_status ON bridge_messages(status);
CREATE INDEX idx_bridge_messages_created_at ON bridge_messages(created_at);

-- Trigger to update signatures_collected count
CREATE OR REPLACE FUNCTION update_signatures_collected()
RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        UPDATE bridge_messages 
        SET signatures_collected = signatures_collected + 1
        WHERE event_hash = NEW.event_hash;
    ELSIF TG_OP = 'DELETE' THEN
        UPDATE bridge_messages 
        SET signatures_collected = signatures_collected - 1
        WHERE event_hash = OLD.event_hash;
    END IF;
    
    RETURN COALESCE(NEW, OLD);
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trigger_update_signatures_collected
    AFTER INSERT OR DELETE ON validator_signatures
    FOR EACH ROW
    EXECUTE FUNCTION update_signatures_collected();

-- Function to mark message as ready when threshold is met
CREATE OR REPLACE FUNCTION check_signature_threshold()
RETURNS TRIGGER AS $$
BEGIN
    -- Check if we've reached the required threshold
    IF NEW.signatures_collected >= NEW.signatures_required AND NEW.status = 'collecting' THEN
        UPDATE bridge_messages 
        SET status = 'ready_for_relay', completed_at = NOW()
        WHERE id = NEW.id;
    END IF;
    
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trigger_check_signature_threshold
    AFTER UPDATE OF signatures_collected ON bridge_messages
    FOR EACH ROW
    EXECUTE FUNCTION check_signature_threshold();

-- View for ready messages with all signatures
DROP VIEW IF EXISTS ready_messages_with_signatures;
CREATE VIEW ready_messages_with_signatures AS
SELECT 
    bm.id,
    bm.event_hash,
    be.tx_hash,
    be.source_chain,
    be.dest_chain,
    be.bridge_type,
    be.event_data,
    bm.signatures_required,
    bm.signatures_collected,
    bm.status,
    bm.created_at,
    bm.completed_at,
    COALESCE(
        json_agg(
            json_build_object(
                'id', vs.id,
                'validator_id', vs.validator_id,
                'validator_address', vs.validator_address,
                'signature', vs.signature,
                'event_hash', vs.event_hash,
                'message_hash', vs.message_hash,
                'chain_id', vs.chain_id,
                'timestamp', vs.created_at,
                'signature_data', vs.signature_data
            ) ORDER BY vs.created_at
        ) FILTER (WHERE vs.id IS NOT NULL), 
        '[]'::json
    ) AS signatures
FROM bridge_messages bm
JOIN bridge_events be ON bm.event_hash = be.event_hash
LEFT JOIN validator_signatures vs ON bm.event_hash = vs.event_hash
WHERE bm.status = 'ready_for_relay'
GROUP BY bm.id, bm.event_hash, be.tx_hash, be.source_chain, be.dest_chain, 
         be.bridge_type, be.event_data, bm.signatures_required, 
         bm.signatures_collected, bm.status, bm.created_at, bm.completed_at;

-- Insert default validators (these should be updated with real values)
INSERT INTO validators (id, address, public_key, stake_amount, active) VALUES
('validator_1', '0x742d35Cc6634C0532925a3b8D0C9964E5Bfe7fB4', '0x04f8f3b3e1e2d5c4a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3c4', '100000000000000000000000', true),
('validator_2', '0x8ba1f109551bD432803012645aac136c22C177e9', '0x04a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6', '100000000000000000000000', true),
('validator_3', '0x1aE0EA34a72D944a8C7603FfB3eC30a6669E454C', '0x04c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0', '100000000000000000000000', true);

-- Create indexes after data insertion
ANALYZE;
