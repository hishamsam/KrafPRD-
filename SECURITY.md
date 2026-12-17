# Security Policy

## BYOM Credential Model

KrafPRD is designed as a Bring Your Own Model (BYOM) application:

- Browser-configured API keys are stored in `localStorage` (with automatic 24-hour expiry) and sent per request when invoking an LLM.
- BYOM API keys are **never persisted to SQLite** and must never be logged by the server.
- Optional user authentication uses Argon2 password hashing and `HttpOnly` session cookies.

## Supported Versions

Only the latest state on the default branch and the latest tagged release receive security updates.

## Reporting a Vulnerability

If you discover a security vulnerability in KrafPRD, **please do not open a public GitHub issue**.

Instead:

1. Use **GitHub Private Vulnerability Reporting** ("Security" tab -> "Report a vulnerability") on the repository, or contact the maintainer directly.
2. Include a clear description of the issue, steps to reproduce, affected files/endpoints, and potential impact.

We will acknowledge your report as soon as possible and work with you on a fix before public disclosure.
