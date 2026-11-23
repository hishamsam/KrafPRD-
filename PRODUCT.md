# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Software engineers, indie makers, technical founders, and product teams working in Bahasa Melayu or English who want to turn rough ideas into structured PRDs and task checklists for AI coding agents using their own model subscriptions or local LLMs.

## Product Purpose

SpecKraf guides a user from a short product idea through tech stack selection, clarifying discovery questions, an interactive feature blueprint, and a streaming Markdown PRD with AI revision chat and feature-grouped engineering tasks.

## Positioning

Open-source (MIT), local-first, and Bring Your Own Model (BYOM) across every workflow step — natively supporting OpenAI (ChatGPT), Anthropic (Claude), DeepSeek, Google Gemini, OpenRouter, Groq, xAI, Mistral, Ollama, and custom endpoints without locking users to a single vendor or storing API keys in the server database.

## Operating Context

Single-workspace web application with SQLite persistence for plans/documents/tasks and browser `localStorage` persistence for BYOM credentials, active UI language (`ms` or `en`), and theme preference (`light` or `dark`).

## Capabilities and Constraints

- Strictly bilingual: Bahasa Melayu (`ms`) and English (`en`) only across UI copy, system prompts, and generated artifacts.
- BYOM credentials are supplied per request and never written to SQLite.
- Zero external UI icon dependencies; authored inline SVG icon system.

## Product Principles

1. **Tool disappears into the task**: Operate-mode precision and scanability over decorative chrome.
2. **No silent model lock-in**: Active provider/model is always visible and switchable in one click.
3. **Bilingual parity**: Every label, prompt, and error message reads naturally in both Bahasa Melayu and English.
