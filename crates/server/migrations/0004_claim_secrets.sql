-- Recovery links: a purchase is identified by an opaque secret the buyer can
-- keep (the receipt email, the success screen, or an admin re-send). No account
-- is required; the secret is the account.
ALTER TABLE entitlements ADD COLUMN claim_secret TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_entitlements_claim ON entitlements(claim_secret);
CREATE INDEX IF NOT EXISTS idx_entitlements_email ON entitlements(email);