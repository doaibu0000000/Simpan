## Summary

<!-- Briefly describe what this Pull Request changes and why. -->

-

## Type of Change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor / code cleanup
- [ ] Documentation update
- [ ] Build / CI change

## Verification

- [ ] `npm run typecheck` and `npm run build` pass
- [ ] `npm test` (Vitest) passes
- [ ] `cargo clippy --all-targets -- -D warnings` and `cargo test` in `src-tauri/` pass
- [ ] Manually verified in the desktop app (`npm run tauri dev`) if UI/IPC behavior changed

## Scope Check

- [ ] Changes strictly target public, non-DRM content (no DRM, paywall, private-auth, or CAPTCHA bypasses)
- [ ] No sensitive paths, credentials, or telemetry were introduced
