---
name: rect
description: Declaratively arrange macOS windows across one or more displays with `rect`. Use whenever the user asks to tile, split, center, arrange, capture, or restore macOS application windows, switch workspace layouts via presets/profiles, or inspect open windows and displays.
---

# rect

`rect` is a daemonless, declarative macOS multi-window layout CLI (repo: `tyrchen/rect-rs`). All coordinates use unified AX top-left global visual coordinates (`(0, 0)` at the primary display's top-left corner, `+Y` downward).

## Standard Agent Loop

Follow the four-step closed loop whenever arranging windows:

1. **Observe**: inspect available displays and open windows on the current Space:
   ```bash
   rect inspect --json
   ```
2. **Preview (optional for complex layouts)**: verify computed frames before moving windows:
   ```bash
   rect tile chrome ghostty:50% safari --dry-run --json
   ```
3. **Apply**: execute `tile`, `center`, `preset` (`p`), or `apply` (`--spec -` / `--dsl`) and inspect `placements[].delta` and `skipped`:
   ```bash
   rect tile chrome ghostty:50% safari --json
   ```
4. **Rollback if needed**:
   ```bash
   rect undo --json
   ```

## Common Commands

```bash
# Check Accessibility permission and environment
rect doctor --json

# Equal horizontal split (left to right)
rect tile chrome ghostty axon --json

# Mixed percentages & auto-fill (ghostty 50% centered, chrome & safari split remaining 50%)
rect tile chrome ghostty:50% safari --json

# Center focus with empty margins or flanking windows
rect center ghostty 60% --json
rect center ghostty 50% --sides chrome safari --json

# 2D layout via compact DSL (`|` = row, `/` = col)
rect apply --dsl 'ghostty:60% | (chrome / safari)' --json

# 2D or multi-screen layout via stdin JSON spec (zero quoting ambiguity)
rect apply --spec - --json <<'EOF'
{
  "screen": "main",
  "gap": 8,
  "profile": "reflow",
  "layout": {
    "direction": "row",
    "children": [
      { "app": "ghostty", "size": "60%" },
      { "direction": "col", "children": [
        { "app": "chrome" },
        { "app": "safari" }
      ]}
    ]
  }
}
EOF

# Presets and profiles
rect preset list --json
rect p focus-term --json
rect p tri --profile strict --json
rect preset capture my-desk --json
rect profile list --json
```

## Window Selectors

- `chrome` — matches alias -> exact bundle ID -> exact app name -> prefix -> substring
- `chrome#2` — 2nd matching window in Z-order (1-based)
- `chrome[title~="GitHub"]` — filter by title regular expression
- `id:4821` — exact `CGWindowID` from `rect inspect --json`
- `_` — empty whitespace placeholder (supports sizing, e.g. `_:20%`)

## Notes

- Public macOS Accessibility APIs only observe windows on the **current Space**. If a window is reported in `skipped`, it is either not running or located on another Space.
- Apps with minimum widths (e.g., Axon) or character-cell grids (e.g., Ghostty) may report `status: "applied-with-delta"`; `rect` keeps them inside the display's `visibleFrame` and reports exact `requested`, `actual`, and `delta`.
- If `rect doctor` reports `accessibilityTrusted: false`, instruct the user to grant Accessibility permission to their terminal host app in System Settings -> Privacy & Security -> Accessibility (or run `rect doctor --prompt`).
