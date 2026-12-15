---
name: interval-release
description: >-
  Governs Git workflow, conventional commits, semantic versioning, GitHub Actions CI/CD,
  cross-platform Tauri bundling, checksums, signing, notarization, and release safety for
  Interval. Invoke before any Git commit, workflow edit, packaging, or release task.
---

# Interval Release Skill

Use this skill for all version control, CI/CD, packaging, signing, notarization, and release tasks.

## Strict Safety Rules (Non-Negotiable)

1. Always run `git status` and review `git diff` before committing.
2. Scan staged/changed files for secrets, tokens, certificates, `.p12`, `.pem`, `.key`, `.env`, or hardcoded credentials. NEVER commit private keys or secrets.
3. NEVER run `git push --force`, rewrite shared history (`rebase`/`reset` on pushed branches), or delete remote branches without explicit approval.
4. NEVER push to `main` (or any remote) without explicit user authorization.
5. NEVER publish a public GitHub Release without explicit user authorization.
6. NEVER claim an installer, architecture, or package format is supported unless that artifact has been actually built and verified (either locally or documented as CI-runner-built when cross-OS).
7. NEVER publish failed, skipped-gate, or unverified artifacts.

## Git & Versioning Conventions

- **Branches**: `feat/<slug>`, `fix/<slug>`, `chore/<slug>`, `docs/<slug>`, `release/v<semver>`.
- **Conventional Commits**: `feat:`, `fix:`, `docs:`, `style:`, `refactor:`, `test:`, `build:`, `ci:`, `chore:`.
- **Semantic Versioning (`MAJOR.MINOR.PATCH`)**: Synchronize `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json` before tagging `vX.Y.Z`.

## Release Pipeline Checklist

1. Verify version parity across `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
2. Run all quality gates (`format:check`, `lint`, `typecheck`, `test`, `build`, `cargo fmt --check`, `cargo clippy`, `cargo test`).
3. Build native bundles on native OS runners (`windows-latest`, `macos-latest`, `ubuntu-22.04` / `ubuntu-24.04`).
4. Normalize/verify exact output filenames, generate SHA-256 checksums (`SHA256SUMS.txt`), and verify non-empty artifact existence.
5. Attach release notes (changelog + checksums + installation links + known platform notes) and leave release as draft until explicitly authorized to publish.

## Reference Guides

- [CI/CD & Artifact Matrix](./references/release-matrix.md)
- [Signing & Notarization Guide](./references/signing-notarization.md)
