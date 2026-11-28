# Slides

A keyboard-driven terminal presentation player. Slides use Artbox for lettering, ASCII sprites, and images. The presentation canvas fits the terminal at a 16:9 aspect ratio.

Run the built-in demo from the repository root.

```sh
cargo run --manifest-path slides/Cargo.toml
```

Pass a JSON file to present a deck, or use `--check` to validate the deck and its images.

```sh
cargo run --manifest-path slides/Cargo.toml -- slides/examples/room-to-think.json
cargo run --manifest-path slides/Cargo.toml -- --check slides/examples/room-to-think.json
```

Images use Kitty graphics when Artbox detects support, with a colored character fallback in other terminals. Use `--graphics ascii` or `--graphics kitty` to select the output explicitly.

## Intro to Docker example

Five slides for Linux and Bash users, with diagrams for the build and run flow, port publishing, and bind mounts.

```sh
cargo run --manifest-path slides/Cargo.toml -- slides/examples/intro-to-docker.json
```

[Cover](../assets/screens/slides-docker/01-intro.png) · [Image to container](../assets/screens/slides-docker/02-image-to-container.png) · [Build and run](../assets/screens/slides-docker/03-build-and-run.png) · [Published ports](../assets/screens/slides-docker/04-publish-ports.png) · [Bind mounts](../assets/screens/slides-docker/05-bind-mounts.png)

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

A deck has a `title`, an optional `accent` color in `#RRGGBB` format, and a non-empty `slides` array. Each slide has a `title` for the picker and an ordered `elements` array.

Each element has `bounds` in the form `[x, y, width, height]`. All four values are percentages of the slide canvas, measured from its top-left corner. Fractions are allowed. Bounds must fit inside the canvas.

| `type` | Fields |
| --- | --- |
| `text` | `text` and an optional `style` of `body`, `heading`, `display`, `accent`, or `quote`. Display type picks a font to fit the box, with plain text for smaller boxes and Unicode text. Text wraps in its box. |
| `code` | `code` and an optional `language` such as `rust`, `bash`, or `Dockerfile`. Language names and extensions select syntax highlighting. An absent or unknown language displays plain code. Tabs display as four spaces. |
| `sprite` | `variants`, an array of ASCII drawings ordered largest to smallest, and an optional `color`. Artbox centers the first variant that fits. Use `\n` for row breaks in a drawing. |
| `image` | `src`, a raster image path relative to the deck file. Images keep their aspect ratio and sit behind text and sprites. |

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
