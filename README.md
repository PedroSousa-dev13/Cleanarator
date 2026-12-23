# Cleanarator

Cleanarator is an early Windows desktop prototype for bringing application removal and system cleanup into one interface, inspired by Revo Uninstaller and BleachBit.

## Current state

The React interface provides navigation and previews for application management, system cleanup, developer cleanup, and activity. **This is a prototype:** it does not scan, uninstall, delete files, or generate reports. The Tauri shell has no backend commands yet. No cleanup or security guarantees should be inferred from the design.

## Development

Requirements: Node.js and npm. For the desktop shell, install Rust and the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run dev
npm run build
npx tsc --noEmit
```

The Vite server previews the interface in a browser. The desktop shell is in `src-tauri`; a Tauri CLI workflow still needs to be configured.

## Roadmap

- Enumerate installed Windows applications and safely launch their registered uninstallers.
- Design and implement opt-in discovery of possible uninstall leftovers, with clear provenance and explicit selection.
- Implement category-based system scans, file previews, and confirmed cleanup with protected-path checks.
- Let users select project directories and inspect generated developer files before removal.
- Record operation results and failures, and provide report export.
- Add backend/frontend integration, cancellation, progress, accessibility checks, automated tests, and Windows packaging.
- Choose an open-source license and add contribution and security guidelines before distributing the project as open source.

These are planned features, not claims about current functionality. File deletion and registry handling require careful design and testing.
