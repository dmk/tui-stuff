# Fluid

A small terminal fluid laboratory built with **tui-dispatch 0.7.1** and
**Ratatui 0.30**. Stir colorful ink into a closed tank, watch rising smoke, or
set two sources orbiting a whirlpool. A fullscreen canvas and mint controls
follow Weather, Minesweeper, and Pixel Painter. Variables use the same dark,
canvas-anchored overlay as Paint's layers, with tui-dispatch `TextInput` fields.

<img src="../../assets/screens/fluid-simulator.png" width="900" alt="Fluid simulator with jade, coral, and iris dye and a compact variables overlay">

Run from the repository root:

```sh
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml
```

The ink garden opens running with three automatic sources. Drag to paint and
push dye; right-drag stirs existing dye. A truecolor terminal with mouse support
works best. Use the release build for interactive simulation speed.

## Controls

| Key / mouse | Action |
| --- | --- |
| Left click / drag | Inject the selected dye and push the flow |
| Right click / drag | Stir without adding dye |
| Arrows / Enter | Move a keyboard cursor / inject dye |
| 1–5 / click color | Choose jade, coral, iris, amber, or orchid |
| [ / ] / wheel | Decrease / increase brush radius |
| Space | Pause / resume |
| N | Pause and advance one frame |
| V / click variables | Open the variables form |
| P | Cycle ink garden, smoke, and whirlpool; reset the field |
| E | Toggle automatic sources |
| C | Clear dye and velocity; switch sources off |
| R | Restart the current preset with its original parameters |
| ? | Open help (pauses the clock) |
| Escape | Close an overlay or end a stroke |
| Backtick | Open the tui-dispatch inspector (pauses the clock) |
| Q / Ctrl-C | Quit |

## Variables

| Variable | Range | Effect |
| --- | --- | --- |
| Viscosity | 0–0.01 | Momentum diffusion; higher values smooth the flow |
| Diffusion | 0–0.01 | Dye spreading |
| Vorticity | 0–40 | Restores small curls lost during advection |
| Buoyancy | −3–3 | Positive values lift dye; negative values make it sink |
| Fade | 0–3 / second | Exponential dye dissipation |
| Force | 0–200 | Brush and source stirring strength |
| Dye | 0–12 | Dye added by the brush and sources |
| Radius | 1–12 grid cells | Brush and source size |
| Time scale | 0.1–2 | Simulation time per frame |

Tab / Shift-Tab or Up / Down moves through fields; clicking selects a field.
Typing replaces its initial value. Left / Right, Home / End, Backspace, and
Delete support normal editing. Enter validates and applies the entire draft;
Escape or clicking outside cancels. Ctrl-R loads defaults into the draft.
The active field's range and purpose appear below the inputs. Invalid values
focus the offending field without partially changing the simulation. The form
scrolls on shorter terminals, and the clock stops while it is open.

The simulation uses semi-Lagrangian advection, implicit diffusion,
pressure projection, vorticity confinement, and dye-driven buoyancy. Physics
advances directly at 60 Hz, outside tui-dispatch; actions handle user controls,
settings, and help. Captures and manual frame stepping use two identical
substeps per 30 Hz frame. Closed walls reflect normal velocity; RGB
dye channels mix additively and fade independently. Bilinear sampling smooths
colors on a fixed square-pixel lattice: each pixel spans one terminal column
and one half-row, with two independently colored squares per character cell.
Columns are never split into narrow quadrant strips. Terminal character
resolution still limits the detail. Flat regions use spaces to avoid block-glyph
seams. The field fills the entire terminal, with
compact controls and forms overlaid on the fluid. The original cell scale stays
fixed: a larger window expands the tank instead of magnifying the flow. On
resize, overlapping cells keep their dye and velocity; new space starts empty,
and cells outside a smaller tank are cropped. Windows smaller than
**48×18** suspend the clock.

## Deterministic previews

```sh
# Capture the ink garden after 240 frames (8 simulated seconds).
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml -- \
  --render-svg /tmp/fluid.svg --steps 240

# Include the variables overlay, or try another preset.
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml -- \
  --render-svg /tmp/fluid-settings.svg --settings --preset smoke \
  --width 120 --height 42 --steps 360

cargo test --manifest-path apps/fluid-simulator/Cargo.toml
```

SVG capture renders the same Ratatui buffer as the interactive app without
opening a terminal. Interactive mode starts after a short 60-frame warmup;
headless capture defaults to 240 frames. `--steps` controls headless capture.

## Performance

Diffusion passes adapt to the coefficient's convergence bound instead of always
running twenty iterations. Pressure uses red/black successive over-relaxation
followed by residual smoothing. Velocity components and RGB dye share advection
backtraces; reusable buffers avoid extra field copies. Display tone mapping uses
a lookup table. Mouse events are batched between frames, and paused scenes only
redraw when controls change. The simulation grid and physical cell scale stay
the same.

Measure physics and buffer rendering separately (terminal I/O is excluded):

```sh
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml --example benchmark
```

The benchmark reports milliseconds per 1/30 second of simulation, for comparison
with the original app. An interactive 60 Hz update performs half that physics work.
The numerical kernel is optimized in development builds too; release builds also
optimize the terminal dependencies.

## GPU backend and WebAssembly

The default build includes a portable `wgpu` backend with WGSL compute shaders.
Interactive mode tries the GPU first and falls back to CPU if initialization
fails. The HUD and inspector show the active backend. Choose explicitly with:

```sh
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml -- --backend gpu
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml -- --backend cpu
```

GPU mode keeps velocity, RGB dye, pressure, and scratch fields on the device.
Brush input is queued and applied on the GPU, including while paused. Resizing
preserves overlapping cells with GPU copies. The display pass reconstructs and
tone-maps pixels on the GPU; only a compact RGBA8 image is read back for Ratatui.
Readback is asynchronous, with at most one transfer in flight, so input and
physics do not wait for it. A displayed frame can lag physics. Clears and resizes
discard obsolete readbacks so old ink cannot reappear.

Pressure uses 64 Jacobi passes per projection, and implicit diffusion uses
adaptive Jacobi passes. These alternate buffers to avoid cross-workgroup races.
The CPU solver retains its existing SOR/Gauss–Seidel implementation. GPU results
are numerically validated but are not bit-identical across solvers or devices.
SVG captures use CPU by default for reproducibility; `--backend gpu --render-svg
/tmp/fluid-gpu.svg` explicitly selects a GPU capture, which waits for its pixels.

To build without GPU dependencies:

```sh
cargo run --release --manifest-path apps/fluid-simulator/Cargo.toml \
  --no-default-features --features terminal
```

The numerical settings and both solver modules are independent of terminal
code. The same `GpuFluid` and WGSL shaders compile for browser WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
cargo check --manifest-path apps/fluid-simulator/Cargo.toml \
  --target wasm32-unknown-unknown --no-default-features --features gpu --lib
```

A future browser host should await `GpuFluid::new(width, height)`, apply input
with `splat`, and call `step(dt, &parameters)` from its animation loop. On WASM,
`wgpu` selects browser WebGPU; on native platforms it selects a native GPU API
such as Metal, Vulkan, or DX12. Only baseline WebGPU features and limits are
requested. If initialization fails, the host can use `Fluid` as a CPU fallback;
WebGL is not a fallback for these compute shaders.

For direct browser rendering, `device()`, `queue()`, and `state_buffer()` expose
the resources needed by a render pipeline on the same device. The state buffer
contains two `vec4<f32>` values per cell: velocity in the first value's `xy`,
RGB dye in the second value's `xyz`; other lanes are reserved. Cells are row-major
with a one-cell ghost border and a stride of `width + 2`. Obtain `state_buffer()`
after each step or resize because the active buffer alternates. Call `flush()`
before rendering input that was added without stepping. Rendering that buffer
directly avoids terminal-style readback altogether.

This prepares the solver for WebGPU; the current Crossterm executable is still
a native terminal host. A browser entry point, input handling, animation loop,
and canvas or web-terminal presentation remain work for the browser port.

Validate the GPU on a machine with graphics hardware:

```sh
cargo test --manifest-path apps/fluid-simulator/Cargo.toml gpu::tests -- --ignored --nocapture
```

The benchmark now compares CPU and GPU at each terminal size. GPU physics timing
includes completion, not just command submission; display readback is reported
separately from Ratatui buffer rendering. Terminal output is still excluded.
GPU overhead can outweigh its benefits at small grid sizes.

One Apple M4 release-build run (milliseconds per 1/30-second simulation interval):

| Terminal | CPU physics | GPU physics | GPU display readback |
| --- | ---: | ---: | ---: |
| 120×42 | 5.43 | 1.65 | 0.31 |
| 240×58 | 13.98 | 3.01 | 0.29 |
| 360×100 | 37.16 | 7.05 | 0.32 |

These are local measurements, not guaranteed timings on other hardware. The
interactive loop uses 1/60-second physics steps.
