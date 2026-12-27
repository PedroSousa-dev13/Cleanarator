# Cleanarator — Agent Instructions

<!-- Source of truth for all CLI agents. CLAUDE.md and .cursorrules are symlinks
     (or synced copies on Windows) to this file. Keep them in sync. -->

## Project Overview & Tech Stack

- Windows-first Tauri v2 desktop app for deep cleaning: uninstall with residual
  removal, temp/cache cleanup, and a developer vertente (build-artifact cleanup
  in user-chosen folders). Inspired by Revo Uninstaller / BleachBit.
- Runtime: Node 26 + Rust 1.100 (stable), WebView2 · Package manager: npm
  (lockfile: `package-lock.json`; Rust: `src-tauri/Cargo.lock`)
- Framework: Tauri v2 (Rust backend) + React 19 + TypeScript ~6.0.3 +
  Vite ^8.0.16 · State: zustand ^5.1.0
- No env template: the repo uses no `.env` files — registry/disk access is
  direct; never commit secrets.

## Exact Commands (verified on this repo)

```sh
# install (frozen lockfile — use this in worktrees)
npm ci

# desktop app in dev mode (Tauri; frontend served on port 1420, strict)
npm run tauri dev

# frontend dev server only (Vite, port 1420)
npm run dev

# frontend build (typecheck + bundle: `tsc && vite build`)
npm run build

# typecheck (there is no lint script and no frontend test runner in this repo)
npx tsc --noEmit

# Rust backend: check + tests (run from repo root or src-tauri/)
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml   # Windows; use --locked in CI
```

## Architecture & Code Conventions

- Folder map:
  - `src/screens/` — one component per view (dashboard, programas, sistema,
    developer, relatorio); registered in `src/App.tsx` `SCREENS` map
  - `src/components/` — shared presentational components (`Sidebar`, `Screen`,
    `DeleteDialog` — cross-screen confirmation dialog, single instance)
  - `src/state/` — zustand stores: `navigation.ts` (`VIEWS` and `GROUPS` feed Sidebar, Screen and ToolFinder),
    `useCurrentView.ts` (active view), `cleanup.ts` (selection + confirm-dialog
    state), `developer.ts` (separate global cache, project and Docker scans; no developer preselection)
  - `src/api/commands.ts` — `invoke` wrappers and event listeners; ALL shared
    IPC types live here (snake_case→camelCase payloads). `src/api/index.ts`
    re-exports.
  - `src/i18n/messages.ts` — all UI text in PT-PT, keyed by type; Rust error
    codes are mapped to Portuguese text here — raw system strings never hit the UI
  - `src-tauri/src/commands/` — thin command layer: validate args, call core,
    return typed errors, emit progress events
  - `src-tauri/src/core/` — domain logic (scan, system_clean, developer, docker,
    inventory, uninstall, delete + blocklist); registered in `src-tauri/src/lib.rs`
  - `src-tauri/capabilities/default.json` — Tauri capability set (main window)
- Naming: TS files camelCase, React components PascalCase, stores `use<Name>`;
  Rust modules and commands snake_case.
- State management: zustand, one store per feature; the UI never deletes — it
  presents results and sends the user-confirmed list.
- Error handling: typed error-code unions from Rust (`DeleteStatus`,
  `ScanErrorCode`, …) mapped to user text in `src/i18n/messages.ts`; no
  exceptions thrown across the IPC boundary.
- Typing: strict mode ON (`strict`, `noUnusedLocals`, `noUnusedParameters`) —
  no `any`, no silent casts; types live with the module that owns them.
- Clean architecture: `commands → core` layering in Rust; `screens/components →
  state → api → commands` on the frontend. No shortcuts that pollute layering.
- Product rule D-04 (from README): nothing is deleted without explicit
  confirmation; validation and deletion live in Rust, never in the UI.

## Autonomous Execution Rules (CRITICAL)

1. **Plan First:** any task touching >2 files gets a step-by-step plan in
   `.agent/PLAN.md` before code is modified.
2. **Atomic Changes:** small, modular, focused edits. Targeted diffs over whole
   file rewrites.
3. **Zero-Trust Verification Loop:** after every code change run the typechecker
   and the builds/tests above (`npx tsc --noEmit`, `npm run build`,
   `cargo test --manifest-path src-tauri/Cargo.toml`). Fix all errors before
   finishing. Never declare a task "done" without passing verification.
4. **Context Hygiene:** before ending a session, update `.agent/STATE.md` with
   completed work, architectural decisions and pending steps.
5. **Safety Guardrails:** never commit secrets; never put real credentials in
   `.env*` files that are tracked; never run destructive commands (`rm -rf`,
   `git reset --hard`, `git push --force`, `DROP TABLE`) without explicit owner
   approval. Never kill processes by image name — find the concrete PID by port
   (`netstat -ano | findstr :<port>`) and kill only that PID.

## Worktree Setup

New worktree: run `bash scripts/worktree-setup.sh` (copies env files from the
main worktree when present — this repo currently uses none — then installs deps
with frozen lockfiles: `npm ci` + `cargo fetch`). It is idempotent.

## Windows packaging

- `scripts/windows-release.ps1` runs the locked Rust tests and builds NSIS and WiX packages on Windows. Keep the numeric WiX version in sync with the beta suffix. Wine can exercise synthetic registry fixtures but is not a substitute for native WebView2/installer validation.

## Project-Specific Notes

- Target `main` via a GitLab merge request. Use squash after the project quality gate.
  For a manual release, verify the merged tree matches the tested branch and tag the merge commit.
- Windows-first: registry via `winreg`; the delete blocklist
  (`src-tauri/src/core/delete/blocklist.rs`) is a safety boundary — never widen
  it; protected paths must stay non-deletable.
- `README.md` (PT-PT) is the human-facing doc, this file the agent-facing one.
  Refresh `docs/screenshots/` from the browser demo only, never from a real user profile.
- No ESLint/Prettier and no frontend test runner configured yet — verification
  is `tsc --noEmit` + `npm run build` + `cargo test`. Don't add tooling unless
  the task asks.