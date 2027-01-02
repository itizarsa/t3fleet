# t3fleet

macOS menu bar app (Tauri, in `apps/desktop`) that creates my remote T3 Code machines, links them
into T3 Code and sleeps them when idle. [README.md](README.md) covers install, hooks and releases;
[apps/desktop/docs/architecture.md](apps/desktop/docs/architecture.md) covers the code.

- Based on paukraft/t3boat. Add no remote for it: T3 Code lists every remote's PRs.
- `bun run build` builds the app; `cargo test` in `apps/desktop/src-tauri` runs the Rust tests.
- The machines' own setup (bootstrap, hooks) lives in the `machines` repo, not here.
