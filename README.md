# t3fleet

My single tool for remote T3 Code machines: a macOS menu bar app that creates them, keeps them
linked into T3 Code on the Mac, sleeps them when idle and wakes them on use. Private fork of
[paukraft/t3boat](https://github.com/paukraft/t3boat) (remote `upstream`, MIT).

Machines today: skiff and dory on [Boat](https://boat.dev).

## Install

Needs [Rust](https://rustup.rs), [Bun](https://bun.sh) and the T3 Code desktop app.

```sh
scripts/install.sh
```

It builds the app, quits a running t3fleet (or t3boat), and installs `/Applications/t3fleet.app`.
On first start it adopts t3boat's machines from `~/Library/Application Support/dev.t3boat.app`.

## Development

```sh
bun run dev   # menu bar app (Tauri)
```

Architecture: [apps/desktop/docs/architecture.md](apps/desktop/docs/architecture.md).
Pull upstream changes with `git fetch upstream && git merge upstream/main`.

## License

[MIT](LICENSE), from Pau Kraft's t3boat.
