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
    apps, disco, developer, relatorio, settings); registered in `src/App.tsx`
    `screens` map
  - `src/components/` — shared presentational components (`Sidebar`, `Screen`,
    `DeleteDialog` — cross-screen confirmation dialog, single instance)
  - `src/state/` — zustand stores: `navigation.ts` (`VIEWS` and `GROUPS` feed Sidebar, Screen and ToolFinder),
    `useCurrentView.ts` (active view), `cleanup.ts` (selection + confirm-dialog
    state), `appCleanup.ts` (M5.1 per-app cleanup analysis cache),
    `developer.ts` (separate global cache, project and Docker scans; no developer preselection),
    `disk.ts` (M4.1 global disk-scan state: survives screen unmount, only explicit
    Cancel aborts the matching Rust `ACTIVE_SCAN_ID` token)
  - `src/api/commands.ts` — `invoke` wrappers and event listeners; ALL shared
    IPC types live here (snake_case→camelCase payloads). `src/api/index.ts`
    re-exports.
  - `src/i18n/messages.ts` — all UI text in PT-PT, keyed by type; Rust error
    codes are mapped to Portuguese text here — raw system strings never hit the UI
  - `src-tauri/src/commands/` — thin command layer: validate args, call core,
    return typed errors, emit progress events (`elevation.rs` handles grouped
    elevated delete batches and `get_action_capabilities`)
  - `src-tauri/src/core/` — domain logic (scan, disk, mft, scans, system_clean,
    developer, app_cleanup, docker, vhdx, inventory, uninstall, delete + blocklist + recycle,
    elevation, residuals, settings, diagnostics, atomic_write, install_guard,
    snapshot, trace, processes, icons, scheduler, restore_point); registered in
    `src-tauri/src/lib.rs`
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
- Removal modes & elevation (M0.1/M0.2):
  - `DeleteMode { Recycle, Permanent, Simulate }` flows through `delete_items`,
    `delete_registry_residuals` and `delete_docker_images`. Default in UI is
    `recycle`; `permanent` requires extra UI confirmation; `simulate` never
    writes to disk/registry and never launches elevated jobs.
  - Performance: `delete_items_with_recycler` never spawns one COM/STA per
    file. `Simulate`/`Permanent` use a bounded worker pool
    (`available_parallelism().clamp(2, 16)`) preserving input order of results;
    `Recycle` processes chunks of `RECYCLE_BATCH_SIZE` (256) with parallel
    preparation and **one** `IFileOperation` per chunk (`Recycler::recycle_batch`;
    `FOFX_EARLYFAILURE` fallback per item on the same STA). `delete:progress`
    is throttled to 100 ms (always emits the final `done == total`).
    `plain_metadata`, blocklist, exclusions, `install_guard` and typed reasons
    remain enforced in Rust for every item.
  - Result mapping in `commands/delete.rs` and `core/elevation.rs` is 1:1 by
    position (never a `HashMap` keyed by path, which collapses duplicates).
- Background disk scan: `src/state/disk.ts` holds scan state globally so screen
  unmount never cancels the backend. `analyze_disk(path, scan_id)` and
  `cancel_disk_scan(scan_id)` use a frontend-generated monotonic token;
  `commands/scan.rs::ACTIVE_SCAN_ID` uses `fetch_max` on claim and
  `compare_exchange` on cancel, so a delayed Cancel cannot abort a newer scan.
  Cancellation returns typed `ScanError::Cancelled` (`"cancelled"` in TS),
  never a generic `Io` error.
- Analysis performance (WP1/WP2.1, beta.9):
  - `core/disk.rs` cache v2 (`CachedFolder.children` stores each direct
    subdirectory's subtree size, accumulated bottom-up by
    `scan_folder_from_entries` in one explicit-stack pass). `load_folder_cache`
    looks up the target's own/ancestor cache for an exact `CachedFolder`;
    `try_cached_drilldown` validates `dir_mtime_ms` + 1-level `entries_signature`
    from `list_dir` and rebuilds the `DiskReport` directly (`ScanBackend::Cached`,
    `cache_hits = 1`, `cache_misses = 0`) without `walk_report`; invalid entries
    fall back to the normal walk. `ScanOrigin::DrillDownCached` skips duplicate
    `record_scan`.
  - `core/parallel.rs::map_ordered` provides a bounded pool (`clamp(2, 8)`)
    preserving input order; used by `system_clean.rs::analyze_system_clean`
    (5 categories) and `developer.rs::measure_caches` / `analyze_developer_roots`.
- Uninstaller identity, snapshot & trace (M1/M2):
  - `inventory.rs` normalizes `InstallLocation`/`DisplayIcon` (quotes, `%VAR%`,
    `,0` suffix) into `InstalledProgram.install_location`/`display_icon`.
  - `residuals.rs` detects extra roots (LocalAppData\Programs, ProgramData,
    LocalLow, Common Files, Start Menu, Desktop `.lnk`), `InstallLocationFolder`
    (consult-only while installed: `Residual.removable == false`) and
    `PublisherFolder` (generic publishers skipped). `RegistryTarget::{Key, Value}`
    is the typed allowlisted registry target: leaf of Uninstall roots,
    `Run`/`RunOnce` values (backup `.reg` mandatory) or
    `HKLM\SYSTEM\CurrentControlSet\Services\<token>` (manual/admin).
    `ElevatedJob.registry_targets` carries them to the elevated worker.
  - `install_guard.rs`: never delete a folder equal to or an ancestor of another
    installed program's `InstallLocation` (checked in detection, `delete_items`
    command and elevated worker → `DeleteReason::AncestorOfInstalledProgram`).
  - `snapshot.rs`: injectable `SnapshotScope`; snapshots persisted atomically in
    `%LOCALAPPDATA%\Cleanarator\Snapshots` (10 files / 30 days). Diff filters in
    series: noise (`is_noise_entry`), time window (`DiffFilter`), mandatory
    anchor (`anchor_level` → `Probably`/`Related`). `Run`/`RunOnce` are explicit
    roots and exempt from the `Microsoft\Windows\*` noise rule.
  - `trace.rs`: traced-install profiles in `%LOCALAPPDATA%\Cleanarator\Traces`
    (10 / 30 days); `complete_uninstall_analysis` prefers a traced profile over
    guessing (`source: "traced"`).
  - `processes.rs`: ToolHelp listing only — **never kills processes**. UI shows
    running executables under `InstallLocation` and asks the user to close them.
    Without an official uninstaller the UI says "resíduos limpos", never
    "desinstalação confirmada".
  - `icons.rs`: `SHGetFileInfoW` → PNG (pure-Rust STORE deflate + base64) cached
    in `%LOCALAPPDATA%\Cleanarator\Icons`; missing icon falls back to name initial.
  - `ProgramsScreen.tsx` orchestrates: confirm → snapshot → official uninstall →
    running apps check → (forced confirm) → second snapshot/diff → results →
    shared `DeleteDialog`. It also owns multi-select batch queue/report and the
    "Rastrear instalação…" action.
  - Recycling uses COM `IFileOperation` with `FOF_ALLOWUNDO` + `FOFX_EARLYFAILURE`
    on a dedicated STA thread (`core/delete/recycle.rs`); crate `windows` 0.62
    (already in Cargo.lock via Tauri). `Recycled` has `freed_bytes = 0`.
  - Item outcomes carry typed `reason: DeleteReason` codes mapped in
    `src/i18n/messages.ts` (`DELETE_REASON_MESSAGES`) — never PT-PT strings from
    Rust (`detail` is only for `.reg` paths or CLI stderr).
  - Elevation (`core/elevation.rs`) relaunches own exe via `ShellExecuteExW`
    (`runas`) with `--elevated-job <job.json>`; `main.rs` intercepts that flag
    BEFORE Tauri/WebView for headless execution. Jobs/results use atomic rename
    in `%LOCALAPPDATA%\Cleanarator\Jobs`; timeout never kills the worker.
    Never put `requireAdministrator` manifest on the app.
- Settings, exclusions & diagnostics (M0.3/M0.5):
  - Settings live in `%APPDATA%\Cleanarator\settings.json` (`schema_version = 1`,
    atomic write via `core/atomic_write.rs`); corrupted/future-schema files are
    renamed to a non-overwritten `.bak` and replaced by defaults. Frontend store
    `src/state/settings.ts` owns persistence and one-time `localStorage`
    migration; other stores persist via `useSettings.getState().save(...)` and
    must not write these keys to `localStorage` (avoids import cycles:
    `settings.ts` never imports other stores).
  - Exclusions (`ExclusionList` in `core/settings.rs`) are enforced in Rust on
    every deletion command and inside the elevated worker (union job ∪ disk) —
    never only in UI. Excluded items return `Protected` + `ExcludedByUser`.
  - Diagnostics logs (`%LOCALAPPDATA%\Cleanarator\logs\<YYYY-MM>.jsonl`, append-only,
    30-day rotation) record typed counts/reasons only (no personal paths) and are
    NEVER written in `Simulate` (zero disk writes in simulation). Diagnostic ZIP
    uses pure-Rust STORE writer (no new crates).
- Developer VHDX compaction & cache table (M3.1/M3.2/M3.3, WP3/WP4 beta.10):
  - `core/vhdx.rs` discovers `ext4.vhdx` under
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\<GUID>\BasePath`
    (enriched with `wsl -l -v` distro name/state and `wsl --version` sparse
    support), with the `%LOCALAPPDATA%\Packages\*\LocalState\` and Docker
    Desktop VHDX paths as fallback; **never deletes a `.vhdx`**, only compacts.
    WSL plans add `CompactStep::WslFstrim` (`wsl -d <distro> -- fstrim -a`)
    before `WslShutdown`, then `Optimize-VHD -Mode Full` (Hyper-V) or `diskpart`
    (`attach vdisk readonly` → `compact vdisk` → `detach vdisk`), and optionally
    `WslSetSparse` (`wsl --manage <distro> --set-sparse true`) via
    `enable_vhdx_sparse`; `validate_job` strictly enforces step order and forbids
    WSL steps for Docker Desktop. `WslFstrim`/`WslSetSparse` are best-effort;
    compaction failure still fails the job; timeout never kills the worker.
    Atomic job/result files; `--compact-vhdx <job.json>` headless worker
    dispatched in `main.rs` BEFORE Tauri/WebView via
    `elevation::launch_elevated_args`. UI warns explicitly that `wsl --shutdown`
    stops **all** WSL distros.
  - `core/developer.rs`: typed `CACHE_LOCATIONS: &[CacheLocation]` with `Base`
    (including `RoamingAppData`, `EnvOrHome`, `EnvOrLocalAppData`),
    `CacheImpact { Safe, Redownload, ManualOnly }`, `requires_close`,
    `requires_admin`. WP3 adds regenerable caches for bun, deno, uv, Poetry,
    VS Code `CachedData`/`Cache` (never `User`), vcpkg, Conan v1/v2, CMake,
    node-gyp, Docker buildx and Android build-cache; `ManualOnly` artifacts
    (Hugging Face/Ollama models) are `DevRemoval::NotRemovable` and never
    auto-removable; Unity `Library` guarded by
    `ProjectSettings/ProjectVersion.txt`. `suggest_developer_roots` proposes
    existing project roots as an **optional** UI panel only — `developer.ts`
    never preselects roots. `DevArtifact.last_modified_ms` comes from
    `scan::tree_stats` (project age shown in UI). `measure_caches` and
    `analyze_developer_roots` measure independent rows/roots through
    `core::parallel::map_ordered` (pool `clamp(2, 8)`, order preserved).
  - `core/docker.rs` + `commands/developer.rs` (WP4): `collect_docker` runs
    `docker system df --format`, `docker system df -v`, `docker buildx du`
    (fallback `docker builder du`) and the existing dangling-image/volume
    commands; `DockerReport.summary` feeds four UI blocks (Images, Containers,
    Local Volumes, Build Cache) with size/reclaimable.
    `delete_docker_build_cache` only prunes confirmed IDs via
    `docker buildx prune --filter id=<id> -f` through `DeleteDialog` and
    `DeleteMode`; volumes stay `NotRemovable { ManualConfirmation }`.
    **Never** invoke `docker system prune -a` or `docker volume rm`.
  - `core/parallel.rs`: shared `map_ordered(count, f)` (`std::thread::scope`,
    work queue + indexed result slots); reuse it for independent read-only
    measurements instead of ad-hoc parallel maps. `analyze_system_clean` uses
    it for the five cleanup categories without changing report order.
- Fast disk scan, NTFS MFT, comparison & file types (M4.1/M4.2/M4.3, beta.9 WP1):
  - `core/disk.rs`: parallel top-level subtree walk (`std::thread::scope`),
    incremental cache in `%LOCALAPPDATA%\Cleanarator\Scans\Cache` keyed by
    directory mtime + direct entry signature (fresh `plain_metadata` to avoid
    stale Windows directory mtime), `DiskReport { backend, cache_hits,
    cache_misses, by_type }`, `FileTypeCategory` aggregation in the same pass.
  - Cache format v2 (`CachedFolder.children`) stores full summaries for every
    direct child of the scanned root plus large descendants
    (`CACHE_DESCENDANT_MIN_FILES = 500`); top-level summaries are computed
    bottom-up with an explicit stack. `analyze_with_origin` validates a matching
    cached folder from the target's own/ancestor cache with one `list_dir` +
    `dir_mtime` + `entries_signature` check and rebuilds the `DiskReport`
    directly (`cache_hits = 1`, `cache_misses = 0`) without `walk_report`.
    On mismatch it falls back to the normal walk (`ScanOrigin::Primary`).
    `commands/scan.rs::analyze_disk` skips `record_scan` only for
    `ScanOrigin::DrillDownCached` so cached drill-downs do not pollute
    `list_disk_scans`/comparisons. Cache version mismatches are ignored.
  - `core/mft.rs`: reads raw `\\.\C:` when root is a volume root and access is
    granted; parses NTFS boot sector, `$MFT` runlist, FILE records with fixups,
    `$STANDARD_INFORMATION`/`$FILE_NAME`/`$DATA`, rebuilds FRN→parent tree and
    recursive folder totals. Returns `Ok(None)` → automatic fallback to walk.
  - `core/scans.rs`: `ScanSummary` persisted in `%LOCALAPPDATA%\Cleanarator\Scans`
    (20 files / 90 days); `list_disk_scans` and `compare_disk_scans` produce
    `DiskComparison` (`FolderDelta`, `FileDelta`) of what grew between two scans.
- App cleanup (M5.1):
  - `core/app_cleanup.rs`: declarative typed rules — `APP_RULES: &[AppRule]`
    (`app_id`, brand `display_name`, `requires_close`, `processes` for listing
    only, `scope: Fixed | Chromium { root_rel } | Firefox { root_rel }`,
    `paths: &[AppPathRule { base, rel, risk }]`). Reuses `developer::Base`
    (new `RoamingAppData` variant); risk is dedicated
    `AppRuleRisk { Cache, Review }` (NOT `CacheImpact` — `ManualOnly` semantics
    don't fit). `analyze_app_cleanup(roots, blocklist, exclusions)` reports
    ONLY existing folders (`plain_metadata` + `is_dir`), measures via
    `scan::tree_stats`, marks `protected`/`excluded`; Chromium profiles are
    `Default` + `Profile N`, Firefox enumerates `Profiles\*`. Adding an app =
    adding a table row (no per-app logic).
  - Commands: `analyze_app_cleanup` (read-only) and `list_app_processes`
    (validates `app_id` against `APP_RULES`, `Err("unknownApp")` otherwise,
    uses `processes::running_by_name` — listing only, never kills).
    Deletion reuses `delete_items` with `DeleteMode` — no parallel removal path.
  - UI: `apps` view (`AppCleanupScreen.tsx` + `state/appCleanup.ts`); nothing
    preselected; risk/age badges; «Fecha a app» warning lists running
    executables (never kills); cross-screen `DeleteDialog` (recycle default).
    Demo equivalents: `demo.appCleanup()` / `demo.appProcesses()` (invariant 8).
- Scheduled cleanup (M5.2):
  - `core/scheduler.rs` + `commands/scheduler.rs`: opt-in profile in `settings.json`
    (`schedule`, additive `schema_version = 1`, `enabled = false` default); registers
    `CleanaratorAutoCleanup` via `schtasks.exe` for the current user without
    `/RU`/`/RP`/`/RL HIGHEST` (no elevation/password). Headless
    `--auto --profile <id>` worker revalidates each item through `delete_items`
    (blocklist + exclusions) and writes atomic JSON reports in
    `%LOCALAPPDATA%\Cleanarator\Reports` (20 / 90 days). `run_schedule_now` never
    kills the worker on timeout.
- Restore point (M6.1):
  - `core/restore_point.rs` + `commands/restore_point.rs`: opt-in
    (`restore_points = false` default, thresholds `restore_min_items` /
    `restore_min_bytes`), injectable `RestorePointRunner`/`ProtectionProbe`;
    `--restore-point <job.json>` headless elevated worker runs
    `Checkpoint-Computer` in the same elevated job as grouped deletions (single
    UAC). Timeout never kills the worker; typed `RestorePointStatus` always
    returned/shown in `DeleteDialog` (never PT-PT strings from Rust).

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
  the task asks. `cargo test` runs natively on Windows (and in Wine on CI/Linux).
  Note: the test `synthetic_registry_key_is_detected_and_deletable` shells out
  to `reg.exe` (invariant 3); in environments with `reg.exe` on a Program
  Blacklist it fails until unblocked in the tool's Security Center settings —
  never work around that policy in code.