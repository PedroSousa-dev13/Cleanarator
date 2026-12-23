# Cleanarator — product and implementation plan

This plan is based on the `cleanarator-mvp` revision `0406cc1`, currently launched from `.mvp-run`. The separate `feature/etapa-1-scaffold` checkout and its preview redesign do not contain the MVP backend. Preserve the MVP as the source of truth when integrating the redesign. This assessment is based on source inspection, not a complete runtime or security audit.

## Goal and scope

Build a Windows-first, open-source desktop application combining understandable, selective system cleanup with application uninstall and leftover review. Developer cleanup is an additional feature. Prioritize a trustworthy core over claiming complete parity with every commercial feature. Revo's free and Pro editions differ; Pro-only functions are identified below.

## What exists today

- Windows registry-based application inventory (machine and current user), official uninstaller invocation, and heuristic leftover discovery for common folders and uninstall registry keys.
- System analysis for user and system temporary files, Windows Update downloads, Chrome/Edge/Brave caches, and the Recycle Bin; preview and selected deletion flows exist.
- Developer scans of chosen roots for build/dependency artifacts and Docker resources, with selected deletion of supported artifacts and dangling images; volumes are reported but not automatically deleted.
- Dashboard, deletion confirmation, progress/results, and CSV export for the last operation; Portuguese UI and native folder selection.
- Rust tests exist in several modules. Their presence does not establish that all workflows work correctly on a real machine.

## Comparison and gaps

| Capability | Current MVP | Work needed |
| --- | --- | --- |
| BleachBit-style cleaner selection and preview | Partial: fixed categories, preview and selection | Explain each category, impacts, scope and errors; offer granular options and more cleaners. |
| Browser and application privacy data | Partial: Chromium-family caches | Add Firefox and other application cleaners; separately opt into cookies, history and sessions, with consequences explained. |
| Extensible cleaner rules | Fixed code | Design a reviewed rule format and update process; assess optional Winapp2 support and licensing before adoption. |
| File shredding and free-space wiping | Not found | Optional later feature; research filesystem/SSD limitations and avoid guarantees of secure erasure. |
| Installed desktop applications | Registry inventory exists | Verify 32/64-bit and per-user coverage, duplicates, metadata, sorting, filtering, and slow/error states. |
| Official uninstall and leftovers | Implemented with name/location heuristics | Validate result handling and confidence; improve matching and make origin and uncertainty clear. |
| Windows Store apps | Not found | Evaluate discovery and per-user removal using supported Windows APIs. |
| Forced uninstall, Hunter mode, monitored installs | Not found | Revo Pro features: evaluate as later milestones; define safe evidence and recovery before implementation. |
| Backups and recovery | Protected-path blocklist exists; no complete recovery workflow identified | Add recoverable deletion where feasible, registry backups, restore guidance and explicit handling of irreversible operations. |
| Reports | Last operation and CSV | Verify lifetime/persistence, add useful history and readable partial failure details. |
| Linux support | Windows-first implementation | Decide whether cross-platform support is in scope; BleachBit also supports Linux. |

References: [BleachBit features](https://www.bleachbit.org/features), [BleachBit cleaning and erasure documentation](https://docs.bleachbit.org/doc/shred-files-and-wipe-disks/), [Revo Uninstaller manual](https://www.revouninstaller.com/online-manual/uninstaller/), [Revo Uninstaller Pro features](https://www.revouninstaller.com/products/revo-uninstaller-pro/). Comparison is a practical gap assessment, not an exhaustive catalog of either product.

## Priority 0 — establish a reliable working base

- [ ] Move work to a proper Git checkout/worktree of `cleanarator-mvp` or its merged `main` revision; `.mvp-run` is an extracted runtime copy, not a Git checkout. Preserve the scaffold changes separately.
- [ ] Restore any interrupted npm installation in the scaffold checkout when it is next needed; avoid changing the running MVP's dependencies.
- [ ] Audit existing tests, run build and test suites, and document supported Windows versions and prerequisites.
- [ ] Exercise inventory, read-only scans, preview, cancellation, uninstall and deletion with disposable fixtures or a Windows VM; record actual behavior and known failures.
- [ ] Audit destructive paths and backend authorization before expanding features: canonicalization, junctions/symlinks, path aliases, root boundaries, non-C Windows installations, revalidation at deletion time, races, and registry scope. Blocklist currently hardcodes several `C:` locations; Windows temp and update targets under `C:\Windows` may consequently be protected. Verify and design narrow, explicit safe rules.
- [ ] Review uninstall command parsing, execution and timeout handling, and residual matching for ambiguity. Never claim a match is definitely safe merely from a program name.

## Priority 1 — interface redesign on the real MVP

- [x] Establish a consistent desktop layout with clear navigation, header, responsive sidebar, and shared visual styling on the real MVP screens. Existing functional screen components remain wired.
- [ ] Overview: show last scan and operation status, clearly distinguish unscanned from zero results, and provide shortcuts to each workflow.
- [ ] Applications: searchable and sortable list, helpful metadata, missing-uninstaller state, and a guided uninstall → scan → review → confirm → results flow.
- [x] System cleanup: distinguish partial scans, unscanned locations, protected items and selectable size. Show scanned paths and provide one preview action for the current selection.
- [ ] System cleanup: group categories by source, expand descriptions of cleanup consequences, and verify preview and selection on Windows.
- [ ] Developer cleanup: show selected roots and artifact paths, describe rebuild consequences, distinguish filesystem items, Docker images and volumes.
- [ ] Confirmation: summarize exactly selected items, location, size, irreversible effects, and failures; provide an easy way back and avoid preselecting uncertain leftovers.
- [ ] Activity: show results and partial failures in plain language; keep CSV export discoverable and state clearly whether history persists.
- [x] Add visible keyboard focus, reduced-motion handling, responsive navigation and Portuguese labels as part of the shared UI refresh.
- [ ] Validate with representative users and screenshots at minimum window and common desktop sizes. Existing backend wiring and screen states remain connected; visual user validation is outstanding.

## Current implementation log

- [x] Verified the five system-cleanup fixture tests on Windows, including protected-item classification and removal of selected fixture items only.
- [x] Ran the read-only Windows smoke test through the production scanner. User Temp returned 1,848 items with none protected. Windows Update returned 13 items, all protected. System Temp returned Access Denied before any entries could be read. Browser caches returned results from six locations, and the Recycle Bin returned partial results with Access Denied. Counts describe this run only.
- [x] Identified the protection rule. The default blocklist covers the entire `C:\Windows` tree, including `%SystemRoot%\Temp` and `%SystemRoot%\SoftwareDistribution\Download` when Windows is installed at that path. The scanner marks matching items protected and the deletion backend checks the same blocklist. The user temp folder is resolved separately from `TEMP` or `TMP`.
- [x] Route Windows-managed cleanup through Windows Storage settings. System Temp and Windows Update scan results stay out of Cleanarator's selection even when Windows is installed on another drive. Windows controls which categories are available and handles the removal confirmation.
- [ ] Verify the Storage settings handoff and Windows confirmation on each supported Windows version. Audit protected paths across Windows installation locations separately.
- [x] On the current Windows machine, clicked the Storage button in the running Cleanarator desktop app and observed Windows Settings open.
- [ ] Confirm the exact Storage destination and its review screen. Windows Settings inspection was unavailable to the automation session.
- [ ] Complete interactive preview, cancel and confirmation with a disposable fixture. Desktop automation stopped before these steps. The existing Windows fixture deletion test still passes independently.
- [x] Relaunched the Windows desktop app with a disposable user-temp fixture and started the scan from System Cleanup. The fixture file remained present after the workspace update interrupted interaction.
- [ ] Resume the fixture run through preview, cancel, and final confirmation. The workspace update removed the desktop automation runtime before the scan results could be inspected. Windows Settings launch was previously observed; the exact destination still needs visual verification.
- [x] Built the updated desktop frontend and reran the five Windows cleanup fixture tests after adding the Storage handoff.
- [ ] Verify desktop preview, cancel and confirmation in a Windows VM before closing the system-cleanup milestone.

- 2026-12-22: Refreshed the MVP shared desktop shell, sidebar, page spacing, cards, tables, dialogs, controls and responsive layout. `npm run build` (TypeScript plus Vite production build) passed. This is a shared visual pass; the per-screen content and interaction improvements below remain open.
- 2026-12-22: Initial source review confirms the default blocklist protects `C:\Windows` on the C: drive while system cleanup scans `%SystemRoot%\Temp` and `SoftwareDistribution\Download`. The reports may expose these as protected, so this needs safe rule design and Windows integration validation before changing deletion behavior.

## Priority 2 — reliable cleanup and uninstall

- [ ] Implement scan progress and cancellation without blocking the interface; report inaccessible, locked, skipped, changed and protected items accurately.
- [ ] Recheck selected objects and permissions before removal; handle partial failures and ensure estimates do not imply guaranteed reclaimed space.
- [ ] Improve leftover discovery with install location and registry provenance, confidence indicators and per-item selection; support review after failed or previously completed uninstalls only when the evidence is clear.
- [ ] Add recovery strategy: Recycle Bin where appropriate, registry export before changes, and a usable restoration flow. Test failures and permission boundaries.
- [ ] Add automated tests using isolated filesystem/registry fixtures and Windows VM integration tests; include cancellation, locked files, junctions, race conditions and failure reporting.

## Priority 3 — expand coverage

- [ ] Add Firefox and high-value application cleaners with granular options, explicit privacy impacts and safe defaults.
- [ ] Explore an extensible, versioned cleaner rules catalog; verify third-party rule provenance, update integrity and licensing.
- [ ] Evaluate Windows Store applications, previously uninstalled software, batch uninstall, and optional forced uninstall. Document supported scenarios and recovery first.
- [ ] Consider installation monitoring, Hunter mode, shredding and free-space wiping only after the core is stable; define their limitations and user value before committing.
- [ ] Decide whether Linux support and portable builds are product goals, and record platform-specific differences.

## Priority 4 — open-source release

- [ ] Choose and add a license with the owner's approval; check dependency licenses and third-party cleaner rules.
- [ ] Replace scaffold documentation with MVP setup, development, architecture, supported features, limitations, and contribution instructions.
- [ ] Add security reporting, issue templates, CI for frontend and Windows Rust builds, and release procedures.
- [ ] Produce Windows packages, document update and signing strategy, and test installation and upgrades on clean machines.

## Definition of done for the first usable release

A user can find an installed desktop app, run its official uninstaller and review clearly identified possible leftovers; select supported cleanup categories, preview results, and explicitly confirm removal; see errors and results afterward; and navigate the entire flow by keyboard. Supported operations pass automated fixture tests and Windows VM checks, and recovery limitations are documented. Exact parity with BleachBit or Revo is not a release claim.
