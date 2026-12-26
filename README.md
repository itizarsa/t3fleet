# t3fleet

My single tool for remote T3 Code machines: a macOS menu bar app that creates them, keeps them
linked into T3 Code on the Mac, sleeps them when idle and wakes them on use. Private fork of
[paukraft/t3boat](https://github.com/paukraft/t3boat) (remote `upstream`, MIT).

Machines today: skiff and dory on [Boat](https://boat.dev).

## Install

```sh
brew install --cask itizarsa/tap/t3fleet
```

Upgrade with `brew upgrade --cask t3fleet`. A `v*` tag builds and publishes a release
(`.github/workflows/release.yml`); then bump `Casks/t3fleet.rb` in itizarsa/homebrew-tap.

## Development

```sh
bun run dev   # menu bar app (Tauri)
```

Architecture: [apps/desktop/docs/architecture.md](apps/desktop/docs/architecture.md).
Pull upstream changes with `git fetch upstream && git merge upstream/main`.

## License

[MIT](LICENSE), from Pau Kraft's t3boat.
