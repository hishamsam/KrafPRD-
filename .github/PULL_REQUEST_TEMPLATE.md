## Summary

<!-- Describe what this PR changes and why. -->

## Type of Change

- [ ] Bug fix
- [ ] New feature / enhancement
- [ ] Documentation / i18n update
- [ ] Refactor / chore

## Checklist

- [ ] `npm run check` passes (both host `krafprd-server` and `wasm32-unknown-unknown` `krafprd-app`)
- [ ] `npm test` passes (`krafprd-server` and `krafprd-markdown`)
- [ ] Any new/updated UI strings are bilingual (`ms` and `en`) in `crates/app/src/i18n.rs`
- [ ] BYOM API keys are never logged or persisted to SQLite
- [ ] Added or updated tests for user-visible or protocol changes
