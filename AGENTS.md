# t3fleet

macOS menu bar app (Tauri, in `apps/desktop`) that creates my remote T3 Code machines, links them
into T3 Code and sleeps them when idle. [README.md](README.md) covers install, hooks and releases;
[apps/desktop/docs/architecture.md](apps/desktop/docs/architecture.md) covers the code.

- Fork of paukraft/t3boat (remote `upstream`): pull it with `git fetch upstream && git merge upstream/main`.
- `bun run build` builds the app; `cargo test` in `apps/desktop/src-tauri` runs the Rust tests.
- The machines' own setup (bootstrap, hooks) lives in the `machines` repo, not here.
