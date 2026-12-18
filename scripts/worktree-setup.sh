#!/usr/bin/env bash
# Worktree setup — prepares a fresh git worktree for autonomous agents.
# Idempotent: safe to run every time a worktree is created (Orca).
# Repo: Cleanarator — npm (frontend) + cargo (src-tauri, Rust backend).
set -euo pipefail

CURRENT_ROOT="$(pwd)"
# First line of `git worktree list --porcelain` is the main worktree.
MAIN_ROOT="$(git worktree list --porcelain | awk '/^worktree /{print $2; exit}')"

echo "==> Worktree setup: $CURRENT_ROOT"
echo "    main worktree: $MAIN_ROOT"

# 1) Copy env files from the main worktree when missing here (never overwrite).
#    This repo currently uses no env files; the list stays ready for when it does.
for f in .env .env.local .env.development.local; do
  if [ -f "$MAIN_ROOT/$f" ] && [ ! -f "$CURRENT_ROOT/$f" ]; then
    cp "$MAIN_ROOT/$f" "$CURRENT_ROOT/$f"
    echo "    copied $f from main worktree"
  fi
done

# 2) Install dependencies with frozen/locked flags (fast, deterministic).
if [ -f package-lock.json ]; then
  npm ci
fi
if [ -f src-tauri/Cargo.toml ]; then
  cargo fetch --manifest-path src-tauri/Cargo.toml
fi
if [ ! -f package-lock.json ] && [ ! -f src-tauri/Cargo.toml ]; then
  echo "    no recognised package manager; skipping install"
fi

# 3) Optional repo-specific hooks (e.g. database containers). Uncomment as needed.
# docker compose up -d

echo "==> Worktree Ready"
echo "    root:   $CURRENT_ROOT"
echo "    branch: $(git branch --show-current)"