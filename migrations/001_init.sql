
-- Enum type for proxy kind
DO $$ BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_type WHERE typname = 'proxy_kind') THEN
        CREATE TYPE proxy_kind AS ENUM ('http', 'https', 'socks5');
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS proxies (
  id               UUID PRIMARY KEY,
  host             TEXT NOT NULL,
  port             INT  NOT NULL,
  login            TEXT,
  pass             TEXT,
  kind             proxy_kind NOT NULL,
  country          TEXT,
  provider         TEXT,
  max_concurrency  INT  NOT NULL DEFAULT 1,
  is_active        BOOLEAN NOT NULL DEFAULT TRUE,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  last_health_check TIMESTAMPTZ,
  last_health_ok    TIMESTAMPTZ,
  health_fail_streak INT NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_proxies_active ON proxies(is_active);
CREATE INDEX IF NOT EXISTS idx_proxies_kind ON proxies(kind);

CREATE TABLE IF NOT EXISTS proxy_key_stats (
  proxy_id         UUID NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
  key              TEXT NOT NULL,
  score            DOUBLE PRECISION NOT NULL DEFAULT 0,
  success_count    BIGINT NOT NULL DEFAULT 0,
  fail_count       BIGINT NOT NULL DEFAULT 0,
  last_success_at  TIMESTAMPTZ,
  last_fail_at     TIMESTAMPTZ,
  cool_down_until  TIMESTAMPTZ,
  last_used_at     TIMESTAMPTZ,
  PRIMARY KEY (proxy_id, key)
);

CREATE INDEX IF NOT EXISTS idx_proxy_key_stats_key ON proxy_key_stats(key);
CREATE INDEX IF NOT EXISTS idx_proxy_key_stats_cooldown ON proxy_key_stats(cool_down_until);

CREATE TABLE IF NOT EXISTS leases (
  id              UUID PRIMARY KEY,
  proxy_id        UUID NOT NULL REFERENCES proxies(id) ON DELETE CASCADE,
  key             TEXT NOT NULL,
  issued_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  expires_at      TIMESTAMPTZ NOT NULL,
  last_heartbeat  TIMESTAMPTZ,
  state           TEXT NOT NULL DEFAULT 'active',
  UNIQUE (proxy_id, key, state) WHERE state = 'active'
);

CREATE INDEX IF NOT EXISTS idx_leases_state ON leases(state, expires_at);

CREATE TABLE IF NOT EXISTS events (
  id            BIGSERIAL PRIMARY KEY,
  ts            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  proxy_id      UUID,
  key           TEXT,
  lease_id      UUID,
  kind          TEXT NOT NULL,
  meta          JSONB
);
