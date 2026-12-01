# 04: Modularize client PRD/Tasks pages & enforce full ms/en i18n parity

**What to build:** Break the mutual coupling between the client PRD and Tasks pages via a shared client module, remove unused i18n keys, unify duplicated bilingual lookup tables, and translate all remaining hardcoded English UI strings into both `ms` and `en`.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Shared task helpers and prompt builders live in a dedicated client module so the PRD and Tasks pages have no circular/mutual dependency.
- [ ] All unused i18n dictionary keys are removed, and duplicated bilingual tables (rail steps, Kanban columns, tech layers, starters) are unified in the central i18n module.
- [ ] All previously hardcoded English strings (stream error messages, BYOM protocol dropdown labels, close `aria-label`, and `"Server default"`) are localized in both `ms` and `en`.
- [ ] `npm run check`, `npm test`, and `npm run test:e2e` pass with zero regression.
