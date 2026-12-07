# rect-rs

Declarative, daemonless, agent-first macOS multi-window layout CLI written in Rust (implements `clade:RFC-63`).

Documentation & latest signed macOS releases: **https://tyrchen.github.io/rect-rs/**

## Highlights

- **Declarative horizontal & 2D layouts**: arrange multiple apps in one command (`rect-rs tile chrome ghostty:50% safari`, `rect-rs center`, `rect-rs apply --dsl`, or `rect-rs apply --spec -`).
- **Configurable Profiles & Presets**: define reusable `[profiles.<name>]` (such as `strict`, `reflow`, `auto-launch`, `compact`) and `[presets.<name>]` in `~/.config/rect-rs/config.toml` to control `on_missing`, `gap`, `padding`, `screen`, and multi-screen layouts.
- **Agent-friendly JSON loop**: `doctor` -> `inspect --json` -> `--dry-run --json` -> `tile`/`preset`/`apply --json` (reporting `requested`, `actual`, and `delta`) -> `undo --json`.
- **Rectangle-grade window moving**: RAII `AXEnhancedUserInterface` guard (skipping when VoiceOver/Switch Control is active), dynamic `sizeFirst` vs `positionFirst` ordering for cross-screen moves, AppKit-to-AX coordinate flipping, and `BestEffort` display-bounds clamping.
- **Zero background daemon**: single native Rust binary with millisecond startup.

## Installation & Build

Install the latest Developer ID signed macOS release:

```bash
curl -fsSL https://tyrchen.github.io/rect-rs/install.sh | sh
```

Or build & install signed locally from source:

```bash
make install
```

## Quick Start

```bash
# 1. Check macOS Accessibility permissions (pass --prompt to trigger macOS dialog)
rect-rs doctor

# 2. Initialize starter config (~/.config/rect-rs/config.toml) with sample profiles & presets
rect-rs config init

# 3. Inspect displays and windows on the current Space
rect-rs inspect --json

# 4. Tile windows horizontally
rect-rs tile chrome ghostty axon
rect-rs tile chrome ghostty:50% safari --dry-run
rect-rs center ghostty 60%
rect-rs apply --dsl 'ghostty:60% | (chrome / safari)'

# 5. Use presets and profiles
rect-rs profile list
rect-rs preset list
rect-rs p focus-term
rect-rs p tri --profile auto-launch

# 6. Capture current layout or roll back
rect-rs preset capture my-desk
rect-rs undo
```

## Configuration (`~/.config/rect-rs/config.toml`)

Override the config path with `--config <PATH>` or `RECT_RS_CONFIG`. Precedence from highest to lowest:
`CLI flags` > `Preset / Spec overrides` > `Profile ([profiles.<name>])` > `[defaults]` > built-in defaults.

```toml
[defaults]
screen = "main"
gap = 8
padding = 8
on_missing = "keep-slot" # keep-slot | reflow | launch | error
raise_windows = true
launch_timeout_ms = 3000

[profiles.strict]
description = "Fail if any window is missing"
on_missing = "error"

[profiles.auto-launch]
description = "Launch missing apps and wait for a window"
on_missing = "launch"
launch_timeout_ms = 5000

[presets.focus-term]
description = "Ghostty centered 50%, browsers on both sides"
profile = "auto-launch"
columns = ["chrome", "ghostty:50%", "safari"]
```

## Development

```bash
make fmt      # cargo +nightly fmt --all
make lint     # fmt check + clippy -D warnings
make test     # nextest + doc tests
make audit    # cargo audit + cargo deny check
make ci       # lint + test + audit
```

## License

MIT — see [LICENSE.md](LICENSE.md).
