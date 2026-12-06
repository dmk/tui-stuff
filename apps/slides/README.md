# Slides

A keyboard-driven terminal presentation player. Slides use Artbox for lettering, ASCII sprites, and images. The presentation canvas fits the terminal at a 16:9 aspect ratio.

Run the built-in demo from the repository root.

```sh
cargo run --manifest-path apps/slides/Cargo.toml
```

Pass a JSON file to present a deck, or use `--check` to validate the deck and its images.

```sh
cargo run --manifest-path apps/slides/Cargo.toml -- apps/slides/examples/room-to-think.json
cargo run --manifest-path apps/slides/Cargo.toml -- --check apps/slides/examples/room-to-think.json
```

Images use Kitty graphics when Artbox detects support, with a colored character fallback in other terminals. Use `--graphics ascii` or `--graphics kitty` to select the output explicitly.

## Build mode

Open an existing deck or start a new one at the given path. New decks appear on disk when you save. Image paths resolve relative to the deck file. The editor shows the character preview for images, and presentation mode uses the selected graphics output.

[Workspace](../../assets/screens/slides-build/01-workspace.png) · [Element bounds](../../assets/screens/slides-build/02-element-bounds.png) · [Code editor](../../assets/screens/slides-build/03-code-editor.png)

```sh
cargo run --manifest-path apps/slides/Cargo.toml -- --build my-deck.json
```

Click a slide or element in the sidebar to select it. Drag an element on the canvas to move it. Drag any corner handle to resize it, or press Escape while dragging to undo that drag. The toolbar opens forms, reorders selections, saves, and starts the presentation.

| Key | Action |
| --- | --- |
| Tab / ↑ / ↓ | Switch between Slides and Elements, or select an item |
| N / Enter | Add or edit a slide or element |
| D | Edit the deck title and accent color |
| Ctrl+↑ / Ctrl+↓ | Reorder the selected item |
| Delete | Remove the selected item |
| Shift+arrows / Alt+Shift+arrows | Move or resize the selected element by one percentage point |
| F5 | Present from the current slide. Press F5 or Escape to return |
| Ctrl+S / Q | Save or quit |

In a form, Tab switches fields, F2 applies the edit, and Escape cancels. Use Ctrl+A to replace the current field or paste multiline text, code, or ASCII art. Use Ctrl+N in the sprite form to add another size variant. Enter bounds as `x, y, width, height` percentages. Ctrl+S applies the current form and saves the deck.

Edit a text element to set its foreground and box background, align its text, or override bold, italic, underline, and strikethrough. Click an option or use ← / → to cycle it. For colors, click a swatch or enter `#RRGGBB`. **Default** clears the color override. Select a slide and press Enter to set its canvas background, or use **D** to set the background for the whole deck.

## Intro to Docker example

Five slides for Linux and Bash users, with diagrams for the build and run flow, port publishing, and bind mounts.

```sh
cargo run --manifest-path apps/slides/Cargo.toml -- apps/slides/examples/intro-to-docker.json
```

[Cover](../../assets/screens/slides-docker/01-intro.png) · [Image to container](../../assets/screens/slides-docker/02-image-to-container.png) · [Build and run](../../assets/screens/slides-docker/03-build-and-run.png) · [Published ports](../../assets/screens/slides-docker/04-publish-ports.png) · [Bind mounts](../../assets/screens/slides-docker/05-bind-mounts.png)

Docker's reference material covers [containers](https://docs.docker.com/learn/content/what-is-a-container/), [Dockerfiles](https://docs.docker.com/learn/content/write-your-first-dockerfile/), [port publishing](https://docs.docker.com/engine/network/port-publishing/), and [bind mounts](https://docs.docker.com/engine/storage/bind-mounts/).

## Controls

| Key | Action |
| --- | --- |
| → / Page Down / Space / Enter | Next slide |
| ← / Page Up / Backspace | Previous slide |
| Home / End | First / last slide |
| ↑ / ↓ | Scroll overflowing text |
| Tab | Open the slide picker, then use ↑ / ↓ and Enter to jump |
| H | Hide or show the deck title, progress, and keyboard hints |
| B | Black out the screen. Press B or Escape to resume |
| ? | Open keyboard help |
| Escape | Close the open overlay or exit the presentation |
| Q / Ctrl+C | Quit |

## Deck format

A deck has a `title`, an optional `accent` color in `#RRGGBB` format, and a non-empty `slides` array. Each slide has a `title` for the picker and an ordered `elements` array. An optional `background` color on a slide overrides the deck background.

Each element has `bounds` in the form `[x, y, width, height]`. All four values are percentages of the slide canvas, measured from its top-left corner. Fractions are allowed. Bounds must fit inside the canvas.

| `type` | Fields |
| --- | --- |
| `text` | `text`, an optional `style` of `body`, `heading`, `display`, `accent`, or `quote`, and an optional `format` object. Display type picks a font to fit the box, with plain text for smaller boxes and Unicode text. Text wraps in its box. |
| `code` | `code` and an optional `language` such as `rust`, `bash`, or `Dockerfile`. Language names and extensions select syntax highlighting. An absent or unknown language displays plain code. Tabs display as four spaces. |
| `sprite` | `variants`, an array of ASCII drawings ordered largest to smallest, and an optional `color`. Artbox centers the first variant that fits. Use `\n` for row breaks in a drawing. |
| `image` | `src`, a raster image path relative to the deck file. Images keep their aspect ratio and sit behind text and sprites. |

In a text element’s `format`, use `foreground` and `background` for colors, `horizontal` for `left`, `center`, or `right`, and `vertical` for `top`, `center`, or `bottom`. `bold`, `italic`, `underline`, and `strikethrough` accept `true` or `false`. Omit a flag to inherit the preset. Text boxes have a transparent background and align top-left by default.

```json
{
  "title": "Design review",
  "accent": "#A4DFC9",
  "slides": [
    {
      "title": "Design review",
      "elements": [
        { "type": "text", "bounds": [9, 30, 56, 26], "style": "display", "text": "Review" },
        { "type": "text", "bounds": [9, 62, 56, 20], "text": "November design review" },
        { "type": "sprite", "bounds": [68, 20, 24, 60], "variants": ["+-----+\n|  +  |\n+-----+", "+"] }
      ]
    }
  ]
}
```

See [Room to Think](examples/room-to-think.json) for a complete deck with both an ASCII sprite and a raster image.
