# Contributing to Simpan

Thank you for your interest in contributing to **Simpan**! This guide explains how to set up the project locally, follow repository conventions, and submit a clean Pull Request.

---

## Scope & Policy

Before proposing a feature or fix, please note Simpan's core boundary:

- **Public & Non-DRM Only:** Simpan only processes publicly accessible, non-DRM media. Pull Requests introducing DRM circumvention, paywall bypasses, unauthorized private-account scraping, or CAPTCHA/anti-bot bypasses will not be accepted.
- **Local-First Privacy:** Keep configuration, history, and diagnostics strictly local without third-party telemetry or tracking.

---

## Local Setup

### Prerequisites

- **Rust & Cargo** (stable toolchain)
- **Node.js 20+** and **npm**
- **`yt-dlp`** and **`FFmpeg`** on your system `PATH`
- **Linux (Tauri v2):** `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libgtk-3-dev`

### Run Locally

```bash
npm install
npm run tauri dev
```

To inspect frontend components in a regular browser with mock data (no Rust backend required):

```bash
npm run dev
```

---

## Running Verification Checks

Please make sure all frontend and backend checks pass before opening a Pull Request:

```bash
# Frontend
npm run typecheck
npm test
npm run build

# Rust Backend
cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Code Organization

- **Rust Domain & IPC (`src-tauri/src/`):**
  - Keep business logic inside `src-tauri/src/core/` so it stays testable without a Tauri window.
  - Keep `src-tauri/src/commands/` thin—parse inputs, delegate to `core/`, and map results to serializable IPC payloads.
  - Whenever you change a Rust IPC struct/enum in `src-tauri/src/core/models.rs`, mirror it 1:1 in `src/types/media.ts`.
- **Frontend (`src/`):**
  - Shared IPC bindings live in `src/lib/tauri.ts`.
  - Shared settings defaults/validators live in `src/lib/settings.ts`.
  - Browser-preview sample fixtures live in `src/lib/previewFixtures.ts` so UI views remain focused on presentation and state.
  - Add or update Vitest + Testing Library specs alongside UI or utility changes.

---

## Pull Request Process

1. Fork the repository and create a focused branch from `main` (e.g. `feat/short-description` or `fix/short-description`).
2. Keep commits clear and descriptive (Conventional Commits style such as `feat(...)`, `fix(...)`, `docs(...)`, `refactor(...)`, `test(...)` is encouraged).
3. Fill out the Pull Request template and verify that GitHub Actions **CI** passes.
4. For bug reports, you can copy a privacy-safe system summary directly from **Settings → Copy Diagnostics** inside Simpan.
