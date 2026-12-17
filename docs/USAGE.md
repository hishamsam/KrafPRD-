# KrafPRD User Guide (English)

KrafPRD turns a rough product idea into a structured tech stack, discovery answers, a feature blueprint, a PRD document, and actionable engineering tasks. The interface and generated artifacts support **English** and **Bahasa Melayu** only.

## 1. Before You Start

- A modern browser (Chrome, Edge, Firefox, Safari).
- A model provider credential or local model:
  - API key from OpenAI, Anthropic Claude, DeepSeek, Google Gemini, OpenRouter, Groq, xAI Grok, or Mistral, **or**
  - a local Ollama server or any OpenAI-compatible endpoint.
- Optional: a local account (email/password or Google OAuth) to keep saved plans across sessions and devices. The workspace works without an account.

Your API key stays in browser `localStorage` and expires automatically after 24 hours. It is never written to the server database or logs.

## 2. Configure Your Model (BYOM)

1. Open **BYOM settings** (`Bring Your Own Model`).
2. Choose a **Model Provider** and confirm the **API Protocol** (OpenAI-compatible, Anthropic Messages, or Google Gemini).
3. Pick a **Primary Model** (used for questions, blueprint, and tasks). Optionally choose a stronger **PRD Writer Model**.
4. For custom or local endpoints, enter the **API Base URL** (for example `http://localhost:11434/v1` for Ollama) and model ID.
5. Paste your **API Key** (leave empty for local models that do not require one).
6. Click **Test Connection**, then **Save & Apply**.

If a key expires after 24 hours, re-enter it when prompted.

## 3. Create a Plan

1. On the home screen, describe what you want to build. You can also pick a starter idea or attach `.md` / `.txt` reference files (up to 500 KB each).
2. Submit the idea. KrafPRD saves the plan and moves to **Discovery**.

## 4. Workflow Steps

The top navigation tracks six steps:

1. **Idea** — enter or edit the product idea and attachments.
2. **Discovery** — review and answer the generated clarifying questions. You can regenerate questions, add RAG reference documents, or let KrafPRD search the web for related references.
3. **Tech Stack** — review the recommended stack and regenerate if needed.
4. **Blueprint** — edit the feature map (features, priorities, and scope), then save changes.
5. **PRD Studio** — generate the PRD as a live streaming document; use the AI revision chat to refine it; save and switch between PRD versions; copy Markdown or export PDF.
6. **Tasks** — generate implementation tasks from the PRD and blueprint; track status on the task board; copy individual prompts or all prompts; open **Smart Agent Execution Handoff** to select skills/guardrails and copy the full handoff prompt.

## 5. Saved Plans, Dashboard, and Admin

- **Saved Plans** lists all your plans with status and lets you reopen any plan at a specific step.
- **Dashboard** shows plans, PRD versions, feature maps, and tasks for the signed-in user.
- **Admin** (role-gated) shows aggregate usage and user management (such as subscriptions and billing dates for hosted deployments).
- Use the top bar to switch **language (MS / EN)** and **light / dark theme**.

## 6. Hosted vs. Self-Hosted

- **Self-hosted / open-source mode (default):** unlimited PRD generation, PDF export, and Full Agent Execution Handoff are available without subscriptions.
- **Hosted SaaS mode:** the operator must set `KRAFPRD_SELF_HOSTED=false` and configure Stripe/billing variables. For public hosts, also set `ALLOW_LOCAL_LLM=0` to block requests to private/local model URLs.

See the project `README.md` and `docs/deploy-dokploy.md` for deployment configuration.

## 7. Troubleshooting

| Symptom | Fix |
| --- | --- |
| "No API key configured" | Open BYOM settings, enter your key, and click **Test Connection** |
| Key cleared after a day | BYOM keys expire after 24 hours by design; re-enter the key |
| Attachment rejected | Only `.md` and `.txt` up to 500 KB are accepted |
| Local Ollama fails | Confirm the Base URL (`http://localhost:11434/v1`) and that the Ollama server is running |
| Streaming stops mid-PRD | Keep the tab open; use **Regenerate PRD** or resume the generation if prompted |
| Login or OAuth loop | Confirm the app's `APP_ORIGIN` matches the exact HTTPS domain (no trailing slash) |

## 8. Data & Privacy

- Plans, questions, blueprints, PRDs, and tasks are stored in the server's SQLite database under `DATA_DIR` (`data/prd.sqlite` by default).
- BYOM API keys stay in your browser only.
- Back up `data/` periodically, or export PRDs as Markdown/PDF.
- AI-generated content may contain errors; review before production implementation.
