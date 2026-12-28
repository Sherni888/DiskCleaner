## Summary

Describe what changed and why.

## Safety Checklist

- [ ] No protected path (`Documents`, `Desktop`, `Downloads`, `Program Files`, `Windows\Installer`, `Windows Defender\Quarantine`, Steam libraries, `.ssh`/`.gnupg`/`.aws`/`.kube`) can be deleted or added as a custom folder.
- [ ] Reparse points, junctions, and OneDrive cloud placeholders remain skipped fail-closed.
- [ ] Any new filesystem code has unit tests covering edge cases.
- [ ] All checks pass locally:
  - [ ] `npm run build`
  - [ ] `cargo test --manifest-path src-tauri/Cargo.toml`
  - [ ] `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
