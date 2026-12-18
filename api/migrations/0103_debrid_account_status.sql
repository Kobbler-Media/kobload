-- Last known account state per debrid provider, refreshed daily and on every test, so the
-- health check and the connection strip can say "expires in 3 days" without asking the provider.
ALTER TABLE debrid_providers
    ADD COLUMN account_premium BOOLEAN,
    ADD COLUMN account_expires_at TIMESTAMPTZ,
    ADD COLUMN account_checked_at TIMESTAMPTZ,
    ADD COLUMN account_error TEXT;
