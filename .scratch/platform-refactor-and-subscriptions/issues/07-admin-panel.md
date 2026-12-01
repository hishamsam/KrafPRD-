# 07: Admin Panel for user tiers, analytics & Free Tier limit

**What to build:** Authorize `/api/admin/*` via both an authenticated `admin` User role (`ADMIN_EMAILS`) and the existing `X-Admin-Key` header, and deliver a bilingual Admin Panel UI + API for viewing platform analytics, toggling Users between Free Tier and Free Premium, and configuring the Free Tier PRD generation limit.

**Blocked by:** 06: Free Tier PRD quota, RM 12/month Subscription & User Dashboard

**Status:** ready-for-agent

- [ ] Non-admin Users receive 403/401 on `/api/admin/*`, while Users matching `ADMIN_EMAILS` (or requests with valid `X-Admin-Key`) are authorized.
- [ ] Admin Panel displays platform analytics (total Users, active Subscribers, Free Tier vs. Free Premium counts, total Plans and PRDs generated).
- [ ] Admins can search/list Users and set any User's tier between `free` and `free_premium`, immediately granting or revoking unlimited PRD/PDF/Handoff access.
- [ ] Admins can update the global Free Tier PRD generation limit from the Admin Panel, persisted in `app_settings` and enforced immediately.
- [ ] Server tests and Playwright E2E tests verify admin authorization, `free_premium` override, analytics, and dynamic quota updates in both `ms` and `en`.
