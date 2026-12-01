# Monthly Subscription and Self-Contained User Accounts

KrafPRD originally used passwordless, one-time per-plan Stripe purchases (`claim_secret`) with no user accounts. To sustainably fund VPS hosting without taxing users' BYOM usage, we are moving to a RM 12/month unlimited subscription paired with self-contained email/password authentication (Argon2 + `HttpOnly` session cookies in Axum/SQLite), a User Dashboard, and an Admin Panel.

## Considered Options

- **Keep one-time per-plan purchases without accounts**: Rejected because recurring VPS costs require predictable monthly billing, and users need a dashboard to track subscription due dates and PRD history across sessions.
- **External auth provider (Auth0 / Clerk / OAuth-only)**: Rejected to keep KrafPRD 100% self-contained in a single Rust + SQLite binary on one VPS with zero external auth dependencies.

## Consequences

- **BYOM credentials stay client-side**: API keys remain in browser `localStorage` (never stored in SQLite) and auto-expire after 24 hours for security.
- **Legacy plan compatibility**: Existing `plans` rows without a `user_id` remain readable/claimable so existing SQLite databases upgrade cleanly.
