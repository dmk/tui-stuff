# Pixel Painter

A terminal sprite studio built with **tui-dispatch**, its Modal and TextInput
components, and ratatui. A borderless canvas fills the terminal; layers float
over the artwork and help stays in three short pages.

<img src="../../assets/screens/pixel-painter.png" width="900" alt="Borderless Pixel Painter with floating layers">

## Run

```sh
cargo run --release
cargo run --release -- --project my-sprite.pixel.json --png my-sprite.png
cargo test
```

The project path loads when it exists. `s` saves there, `O` reloads it, and `p`
exports to the PNG path. Defaults: `drawing.pixel.json` and `drawing.png`.
Save a project before quitting to retain editable layers. PNG exports preserve
transparency and use the image's original dimensions.

Try `--project examples/little-garden.pixel.json` for a three-layer sunflower.

## Studio

- Pencil, eraser, flood fill, eyedropper, line, outline and filled rectangles;
  interpolated pointer strokes and one- to four-pixel brushes.
- Twelve transparent layers: add, duplicate, rename, reorder, hide, lock, opacity,
  clear, delete and merge down. The floating layer panel reserves no canvas space;
  `L` hides it. Its controls capture clicks without painting underneath.
- Sixty-four undo steps, including layer changes, new images and opening projects.
  A drag is one step. Tool, color and layer selection leave redo intact.
- `n` opens a size form with editable **Width** and **Height**, from 1 to 128 pixels
  per side. Type to replace the selected value, use Up/Down or Tab to switch
  fields, Enter to create, and Escape to cancel. Invalid sizes keep the current
  image and show an inline error. Creating a new image is undoable.
- Fit mode enlarges or reduces the whole image to the available space. `z` cycles
  three closer views and returns to Fit; `0` goes directly to Fit. When zoomed in,
  a floating minimap shows the image with the visible region tinted. Click or drag
  it to pan; Shift+arrows and the wheel also pan.
- Versioned, validated JSON projects retain every layer and its properties. Merge
  down preserves exact colors and needs two visible, unlocked layers at full opacity.
- Real tui-dispatch modals dim the background and block edits. Backtick opens the
  debug overlay, freezing editing and exposing state and the action log.

Minimum terminal size: 34×24 cells. Rendering, input hit testing, the minimap and
layer overlays share geometry. Editor changes pass through typed `Action`s and a
tui-dispatch `Store`; filesystem effects live in the native runner.

## Controls

| Keys | Action |
| --- | --- |
| Click / drag; right drag | Paint; erase |
| Arrows; Space | Move cursor; paint or set shape endpoints |
| `b` `e` `f` `i` | Brush, eraser, fill, eyedropper |
| `l` `r` `t` | Line, rectangle, solid rectangle |
| `[` `]`; `x`; `-` `+` | Color; swap colors; brush size |
| `z`; `0` | Zoom; fit whole image |
| Minimap; Shift+arrows; wheel | Pan |
| `u` `y`; Ctrl+Z / Ctrl+Y | Undo / redo |
| `L`; Page Up / Page Down | Toggle floating layers; select layer |
| `a` `d` Delete | Add, duplicate, remove layer |
| `v` `k` `o` | Visibility, lock, opacity |
| `<` `>`; `m` | Lower / raise; merge down |
| F2; `c` | Rename; clear layer |
| `s` `O` `p` `n` | Save, open, PNG export, new image |
| `?`; Left / Right in help | Help; switch between Draw, Layers, Files |
| Escape; `q` | Close dialog/cancel shape; quit |
| Backtick | Debug |

Palette, tools, file hints, size label, layer controls and help tabs are clickable.
Click a selected layer's dot for visibility, its lock column to lock it, or its
opacity to cycle 100/75/50/25%. Click the dimensions to zoom, or the title to quit (return to the launcher in the browser).

For a deterministic frame without entering the terminal:

```sh
cargo run -- --project examples/little-garden.pixel.json --render-svg /tmp/pixel-painter.svg
```
