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

## Hooks

t3fleet runs executables in `~/.config/t3fleet/hooks/`, named after the event, like git hooks:

| Hook | When |
|---|---|
| `post-create` | The new machine runs T3 and is added to T3 Code: set it up |
| `post-wake` | After each resume from sleep |
| `pre-delete` | Before the sandbox is deleted (a failure doesn't stop the delete) |

They run on the Mac with `T3FLEET_MACHINE`, `T3FLEET_MACHINE_ID`, `T3FLEET_PROVIDER`,
`T3FLEET_SANDBOX`, `T3FLEET_ENVIRONMENT_ID`, `T3FLEET_LOCAL_URL`, and `T3FLEET`, the app binary,
which doubles as a command line that reaches the machine through the running app (waking it):

```sh
"$T3FLEET" exec "$T3FLEET_MACHINE" -- uname -a          # or a script on stdin
"$T3FLEET" put "$T3FLEET_MACHINE" .config/x.env < x.env  # contents on stdin, mode 600
"$T3FLEET" list
```

Output goes to `~/Library/Logs/t3fleet/hooks.log`; a failure shows a notification. Keep your
hooks in your own repo and link the folder: `ln -s ~/path/to/hooks ~/.config/t3fleet/hooks`.

## Development

```sh
bun run dev   # menu bar app (Tauri)
```

Architecture: [apps/desktop/docs/architecture.md](apps/desktop/docs/architecture.md).
Pull upstream changes with `git fetch upstream && git merge upstream/main`.

## License

[MIT](LICENSE), from Pau Kraft's t3boat.
