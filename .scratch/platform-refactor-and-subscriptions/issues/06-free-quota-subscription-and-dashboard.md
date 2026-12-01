# 06: Free Tier PRD quota, RM 12/month Subscription & User Dashboard

**What to build:** Enforce the Admin-configurable Free Tier PRD generation limit (default: 2 new PRD generations, excluding automatic stream continuation), replace one-time per-Plan Stripe billing with a RM 12/month Subscription + Customer Portal + webhook lifecycle, and add a bilingual User Dashboard showing subscription status, due date, remaining quota, and Plan/PRD history.

**Blocked by:** 05: Self-contained User Auth & 24h BYOM key expiry

**Status:** ready-for-agent

- [ ] Free Tier Users can use Idea, Tech Stack, Discovery, Feature Blueprint, and Tasks freely via BYOM, and can generate up to the configured PRD limit (default 2) without auto-continue passes consuming extra quota.
- [ ] Exceeding the Free Tier PRD limit locks new PRD generation with a bilingual upgrade prompt (transparently noting RM 12/month supports VPS hosting & maintenance) while keeping existing PRDs readable and editable.
- [ ] Stripe Checkout creates a recurring RM 12/month Subscription, webhooks (`checkout.session.completed`, `customer.subscription.updated`, `customer.subscription.deleted`) update User subscription state and `current_period_end`, and Subscribers can open the Stripe Customer Portal.
- [ ] Authenticated Users can open their User Dashboard to view their tier, subscription status, next due date, remaining Free Tier quota, and owned Plan/PRD history.
- [ ] Server tests (including signed Stripe webhook lifecycle tests) and Playwright E2E tests pass for Free Tier quota lock, upgrade flow, and User Dashboard.
