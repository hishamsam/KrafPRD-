# KrafPRD

A local-first, bilingual (`ms` and `en`) Bring Your Own Model (BYOM) specification studio that guides users from a rough product idea to an implementation-ready PRD and engineering tasks.

## Language

**Plan**:
The top-level workspace record for a single product idea, holding its chosen **Tech Stack**, **Discovery** answers, **Feature Blueprint**, **PRD** versions, and **Tasks**.
_Avoid_: Project, workspace, spec

**BYOM (Bring Your Own Model)**:
The operating mode where the user supplies their own LLM provider API key from browser `localStorage` per request, without the server storing credentials in SQLite.
_Avoid_: BYOK-only, server key

**Discovery**:
The clarifying Q&A stage between **Tech Stack** selection and **Feature Blueprint** generation that surfaces requirements and unresolved gaps.
_Avoid_: Questionnaire, interview

**Feature Blueprint**:
The interactive, editable tree of features and sub-features generated from a **Plan**'s idea, **Tech Stack**, and **Discovery** answers before writing the **PRD**.
_Avoid_: Roadmap, feature tree

**PRD (Product Requirements Document)**:
The streamed, versioned Markdown specification generated from a **Plan** and its **Feature Blueprint**, editable manually or via AI revision chat.
_Avoid_: Spec, document

**Task**:
An actionable engineering work item grouped by feature, generated from the **PRD** and tracked through `todo`, `in_progress`, and `done` statuses.
_Avoid_: Ticket, issue

**Agent Execution Handoff**:
The structured prompt and context bundle (`GET /api/plan/{id}/agent-handoff`) that equips an external AI coding agent with the **Plan**'s **PRD**, **Tasks**, and tool/skill setup instructions.
_Avoid_: Export, prompt dump

## Accounts & Billing

**User**:
An authenticated account (email and password) that owns **Plan** records and holds a **Subscription** or **Free Tier** quota.
_Avoid_: Member, customer, profile

**Free Tier**:
The default **User** tier allowing full **BYOM** access up to an **Admin**-configured **PRD** generation limit (default: 2).
_Avoid_: Trial, guest

**Subscription**:
A recurring monthly Stripe plan (RM 12/month) that unlocks unlimited **PRD** generation, PDF export, and full **Agent Execution Handoff** to support VPS hosting costs.
_Avoid_: One-time pass, license

**Free Premium**:
An **Admin**-granted override on a **User** that grants **Subscription** entitlements without Stripe billing.
_Avoid_: Comp, VIP

**Admin**:
A **User** with administrative privileges (configured via `ADMIN_EMAILS` or `ADMIN_KEY`) who manages **User** tiers, views analytics, and sets the **Free Tier** **PRD** limit.
_Avoid_: Superuser, operator

