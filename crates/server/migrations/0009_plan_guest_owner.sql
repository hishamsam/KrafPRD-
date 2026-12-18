-- Anonymous browser ownership for plans created without an account.
ALTER TABLE plans ADD COLUMN guest_id TEXT;
CREATE INDEX IF NOT EXISTS idx_plans_guest ON plans(guest_id);
