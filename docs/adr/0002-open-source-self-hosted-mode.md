# Open-Source Self-Hosted Mode

Following [ADR 0001](./0001-monthly-subscription-and-user-accounts.md), KrafPRD gained user accounts, PRD quotas, and Stripe subscription billing for hosted deployments. However, when running locally or self-hosting via Docker without Stripe credentials, self-hosters were still blocked from Full Agent Execution Handoff and PDF export, and authenticated users hit the 2-PRD quota.

## Decision

Introduce an explicit `self_hosted` mode (`KRAFPRD_SELF_HOSTED` / `SELF_HOSTED` environment variable) that **defaults to `true` whenever no Stripe billing configuration is present**:

- **Self-hosted / Open-Source (`self_hosted = true`)**: Unlocks unlimited PRD generation, PDF export, and Full Agent Execution Handoff (`agent-handoff` and `agent-token`) for all users without requiring a subscription or entitlement row.
- **Hosted SaaS (`self_hosted = false` or any `STRIPE_*` var set)**: Preserves the quota, preview gating, Stripe Checkout, webhook lifecycle, and admin tier management unchanged.

## Consequences

- Cloning the repo or running `docker compose up` provides the complete KrafPRD experience out of the box with zero paywalls.
- Hosted deployments and E2E billing tests continue to exercise the full subscription and entitlement lifecycle without code forks.
