# 05: Self-contained User Auth & 24h BYOM key expiry

**What to build:** Add self-contained email/password authentication (Argon2 hashing + `HttpOnly`, `SameSite=Lax` session cookies in SQLite), bind new Plans to their owning User while keeping legacy unowned Plans compatible, add bilingual Sign In / Register UI, and enforce 24-hour automatic expiry on browser `localStorage` BYOM API keys.

**Blocked by:** 02: Modularize plan HTTP routes & fix Feature Blueprint backfill

**Status:** ready-for-agent

- [ ] Users can register, sign in, sign out, and fetch their current session via self-contained server endpoints backed by `users` and `sessions` tables in SQLite.
- [ ] New Plans are associated with the authenticated `user_id`, while legacy Plans without a `user_id` remain readable/claimable without breaking existing SQLite databases.
- [ ] Browser `localStorage` BYOM credentials record a save timestamp and automatically clear after 24 hours on app load and before outbound requests, displaying a bilingual (`ms`/`en`) prompt to re-enter the API key.
- [ ] Server unit/integration tests and Playwright E2E tests verify registration, sign-in, session persistence, Plan ownership, and 24-hour BYOM key expiry.
