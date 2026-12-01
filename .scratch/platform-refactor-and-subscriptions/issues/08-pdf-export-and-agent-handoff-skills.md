# 08: Subscriber PDF export & smart Agent Execution Handoff

**What to build:** Unlock a clean print-optimized PDF export of PRDs for Subscribers and Free Premium Users, and upgrade Agent Execution Handoff with smart, user-toggleable auto-install instructions for external coding agent skills/MCP plugins (`security-audit-skill`, `playwright`, `impeccable`, Context7, and output-quality skills).

**Blocked by:** 04: Modularize client PRD/Tasks pages & enforce full ms/en i18n parity; 06: Free Tier PRD quota, RM 12/month Subscription & User Dashboard

**Status:** ready-for-agent

- [ ] Subscribers and Free Premium Users can trigger a print-optimized PDF export (`@media print` layout preserving Markdown tables, typography, and rendered Mermaid diagrams); Free Tier Users see an upgrade prompt.
- [ ] Full Agent Execution Handoff (gated to Subscribers and Free Premium; Free Tier sees a labelled preview) includes smart, toggleable skill/MCP auto-install instructions for `https://github.com/cloudflare/security-audit-skill.git`, `https://github.com/microsoft/playwright.git`, `https://github.com/pbakaus/impeccable.git`, Context7, and relevant output-quality skills.
- [ ] The handoff UI defaults Web/UI skills on for web stacks and allows Users to toggle individual skill blocks before copying or fetching the handoff prompt.
- [ ] `npm run check`, `npm test`, and `npm run test:e2e` pass covering PDF export gating, handoff preview vs. full handoff, and skill toggle output.
