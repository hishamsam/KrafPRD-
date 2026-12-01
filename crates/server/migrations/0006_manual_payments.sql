CREATE TABLE IF NOT EXISTS manual_payments (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    amount_rm TEXT NOT NULL,
    reference TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    admin_note TEXT,
    created_at TEXT NOT NULL,
    reviewed_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_manual_payments_user_id ON manual_payments(user_id);
CREATE INDEX IF NOT EXISTS idx_manual_payments_status ON manual_payments(status, created_at DESC);
