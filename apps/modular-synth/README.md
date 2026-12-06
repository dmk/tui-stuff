# Modular Synth

A terminal modular synthesizer with a physical rack, Unicode controls, and hanging patch cables. `tui-dispatch` manages patch state and UI actions; an independent audio engine produces sound.

The first playable version is implemented. The design notes below remain the reference for further development; their Rust snippets illustrate API boundaries rather than complete interfaces.

<img src="assets/showcase.png" width="1000" alt="An eleven-module rack with two patched voices, a sequencer, and fourteen hanging cables">

## Run

```sh
cd apps/modular-synth
cargo run --release
```

For a larger showcase with eleven modules, fourteen cables, and two layered voices:

```sh
cargo run --release -- --patch examples/showcase.patch.json --no-autosave
```

`cargo run --release --example showcase` regenerates that patch and its SVG captures, including a view with the filter value popover open.

The starter patch plays a sixteen-step sequence through an oscillator, resonant filter, envelope-controlled amplifier, and master output. An LFO modulates filter cutoff. The Output panel meters the master mix in eight octave bands, from bass on the left to treble on the right. Each bar fills green at the bottom, yellow in the middle, and red at the top as its level rises.

Press `a` and choose **Oscillograph**. Patch a signal into **IN** to view it on the 60-column trace. To insert the scope in a signal path, connect **OUT** to the next module. OUT passes the input through at unity gain. An unpatched input reads zero.

**Window** sets the sweep duration (2–20 ms), and **Gain** sets vertical magnification (⅛×–8×). For a steady view of a repeating signal, set **Sweep** to rising or falling and place **Trigger** near the middle of the waveform (0 for a centered signal). The scope starts each sweep at that crossing and holds the last trace while it waits for another. Adjust **Window** to fit a few cycles. Set **Sweep** to free to view the latest samples continuously.

The app starts at normal control size. Pan to reveal more rack; use `0` for an overview and `f` to bring the selected module back to working scale. `Esc` backs out of editing and opens the menu at rack level. `?` opens the complete controls overlay. There is no permanent help strip.

| Action | Input |
| --- | --- |
| Select modules or controls | `hjkl` / arrow keys |
| Cycle modules, including while patching | `Tab` / `Shift-Tab` |
| Enter module, edit control, or activate jack | `Enter` |
| Adjust an editing control | `h/l` or arrows; `Shift` for fine movement |
| Numeric entry / reset parameter | `e` / `r` |
| Add / duplicate / delete | `a` / `d` / `x` |
| Move module | Drag its title, or `g`, `hjkl`, `Enter` |
| Patch or repatch | Drag a jack; keyboard: activate source, cycle module, activate destination |
| Disconnect a focused jack | `x` |
| Select / delete a cable | Click cable / `x` |
| Undo / redo | `u` / `Ctrl-r` |
| Pan | `HJKL`, wheel over empty space, right/middle drag, or drag empty space |
| Zoom | `+/-` or `Ctrl-wheel` |
| Fit patch / frame module | `0` / `f` |
| Play / stop; master mute | `Space`; `m` |
| Hide cables | `c` |
| Save / load | `Ctrl-s` / `Ctrl-o` |
| Choose sequencer step | Click it, or focus the grid and use `[` / `]` |
| Change step pitch / gate | Drag or wheel; `Shift-click` or `Shift-Enter` toggles gate |
| Quit | Rack menu, or `Ctrl-c` |

Hovering a knob reveals its exact value and units. Hovering a jack or cable identifies the signal or connection. Keyboard focus reveals the same control information. The menu keeps audio playing.

Patches autosave after edits settle to `rack.patch.json` in the current directory and reload on startup. Use `--patch PATH` to choose another file, `--no-autosave` for explicit saves, or `--silent` to edit without opening an audio device. If audio initialization fails, editing remains available and a notice reports the error. On Linux, building the audio backend requires ALSA development headers.

## MIDI and rhythm

- **MIDI File Player.** Add it with `a`, activate **LOAD**, and enter or paste the path to a type 0 or type 1 `.mid` file. Use **PART** to select a track and channel, and **LOOP** to repeat the full file. `Space` stops the transport and rewinds the clip. To play two parts together, duplicate the module, choose another part, then stop and start the transport. Imports retain the file's note timing and tempo changes. The patch stores the imported notes, so it can reopen without the original file.
- **Live MIDI In.** Choose a keyboard or virtual port with **DEVICE** and select its MIDI channel. It responds while the transport is stopped and supports sustain. Choose **Disconnect** in the device picker to release the port.
- **Clock / Divider.** Set **Tempo** and patch the `1/4`, `1/8`, or `1/16` trigger to a sequencer's **CLOCK** jack, an envelope, or an LFO's reset input. A connected sequencer advances on incoming pulses. An unpatched sequencer uses its own tempo.
- **Noise Generator.** Patch **WHITE** or **PINK** through an envelope-controlled amplifier for percussion, or into the filter for texture.
- **Delay.** Insert between an amplifier and the output. **Time** spans 10–2,000 ms, **Feedback** sets the strength of repeats, and **Mix** blends the dry signal with the echo.

Both MIDI modules output **PITCH**, **GATE**, and **VELOCITY**. In the starter patch, replace the sequencer's pitch and gate connections with the corresponding MIDI outputs. Set the oscillator's **Frequency** to 440 Hz for concert pitch. **VELOCITY** can drive the filter's **CUTOFF** input for accents. Each module plays the newest held note, so separate parts can drive separate synth voices.

## Capture and verification

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -- --render-svg /tmp/rack.svg --width 112 --height 62
cargo run --release -- --render-svg /tmp/overview.svg --overview
cargo run --release -- --render-svg /tmp/menu.svg --menu
cargo run --release -- --render-wav /tmp/sequence.wav --seconds 8
cargo run --release -- --audio-check 2
```

SVG and WAV rendering work without a terminal or audio device. Tests cover connection compatibility and cycles, patch validation, gesture undo/cancel, mouse capture, keyboard patching, zoom and clipping, DSP output, and a callback heap-allocation check under graph-retirement backpressure.

On macOS, render a capture to PNG with native text and seamless block/line glyphs:

```sh
swift -module-cache-path /tmp/synth-swift-cache scripts/render-capture.swift /tmp/rack.svg /tmp/rack.png
```

<img src="assets/menu.png" width="500" alt="A borderless modal menu over the dimmed rack">

The implementation uses 24-cell-high panels, fixed control footprints, reusable viewport-sized cable storage, and 21-particle cables that sleep after settling. Dials have shaded graphite faces and an inset pointer that takes the module accent on focus. Fine Braille curves meet color-matched plugs through short downward leads. Sequencer gates use `u16` bitsets; interaction flags use one byte. Module and cable IDs are monotonic and never reused during the session, including across undo. Audio parameters use atomic `f32` bit representations; graph replacement and retirement use bounded SPSC queues, with graph construction and reclamation on the UI thread.

Current limits are 64 modules and 128 cables, monophonic note sources, and no feedback cycles in the graph. Polyphonic note allocation, cable collision handling, and an effective-modulation readout are future work.

## Design reference

## Visual direction

- The rack occupies the screen, with open space around the modules.
- Use restrained colors, subtle rails, and faceplate fills to distinguish modules. Avoid enclosing UI borders, permanent sidebars, bottom help text, and other persistent clutter.
- Draw knobs, sliders, switches, buttons, sockets, plugs, and meters to resemble physical hardware as closely as terminal cells allow.
- Use Unicode, Braille, and block shading deliberately, accounting for terminal cell proportions.
- Take spacing, palette restraint, and overlay behavior from the ready projects here, especially Pixel Painter and Fluid Simulator. Do not carry over their permanent help text.
- Put commands and settings in a borderless modal menu opened with `Esc` at rack level.

## Rack space and zoom

The rack is an open coordinate space. Scrolling or panning in any direction reveals empty space; there is no finite board to extend or allocate.

Modules snap into rack rows and have a shared, fixed base height. Each module definition has its own fixed width. Module contents never resize or reflow to accommodate the viewport.

Choose control footprints first, build an oscillator panel to establish comfortable spacing, and derive the common rack height from that panel. Freeze the base geometry after that exploration. Small terminals show less rack instead of squeezing controls.

Zoom is a camera operation that shrinks the scene. Zooming out becomes a minimap showing modules and their connections, using the same underlying geometry. It does not trigger a separate responsive panel layout.

- Zoom around the mouse position, or the focused module for keyboard input.
- At overview scale, rasterize module coverage and cables into cells or Braille dots instead of attempting to scale text glyphs.
- Show module names where they fit; focusing a module can reveal its name at normal text size.
- Provide frame-selection and fit-patch commands.
- Keep rack coordinates signed and separate from terminal screen coordinates.
- Keep cable physics in rack coordinates so zooming does not disturb the wires.

## Physical controls and labels

Each control has a canonical footprint, visual geometry, and hit region. Panel spacing derives from these footprints.

- Knobs have a shaded body, a clear pointer, and surrounding ticks. Give important knobs several cells rather than a single glyph.
- Sliders have a track and a distinct movable handle.
- Switches visibly change position.
- Buttons distinguish momentary, latched, and pressed states.
- Sockets distinguish empty and connected states, with plugs visible at cable endpoints.
- Meters and LEDs communicate signal activity and clipping.

Hovering a knob opens a small `ControlPopover`. Keyboard focus provides the same information. Draw this overlay in screen space after the rack and cables so labels stay legible at every zoom.

The popover shows the module, control name, exact value, and units. Where relevant, show the effective modulated value separately from the base parameter value. The knob's base pointer remains stable; a separate marker can indicate modulation.

- Use a short hover delay, immediate display on keyboard focus, and persistent display during adjustment.
- Position the overlay so it does not cover the control being edited.
- The popover does not take focus.
- Direct value entry opens a separate `ValueEditor`.
- Support vertical knob dragging, wheel adjustment, fine adjustment with `Shift`, reset, and numeric entry.

## Patch cables

Draw cables on the 2×4 Braille grid at all zoom levels. Use a filled plug for connected jacks and an open ring for empty sockets. Keep the first and last lead pointing down from the plug, with the free cord hanging between them. Cables have slack, gravity, and a brief damped swing when connected or when a module moves. Let them settle rather than continuously animate. Start with sag and swinging; cable collisions can come later.

- Selecting a jack highlights its cables and opposite endpoints.
- Dim unrelated cables and provide a way to temporarily hide them.
- Cable crossings must not resemble electrical junctions.
- Preserve label and control readability beneath cables.
- Focusing or hovering a cable identifies both endpoints, such as `OSC 1 / OUT → FILTER / IN`.
- Drag a plug to repatch. Releasing a detached plug in empty space disconnects it.
- Keyboard patching uses the same previews, validation, and cancellation rules.

## Input and gestures

Support both mouse and Vim-like keyboard navigation. Mouse clicks establish the same focus used by keyboard interaction. Indicate focus with a brighter label, pointer, or small accent mark rather than a large enclosing border.

Suggested bindings, to refine during implementation:

| Context | Behavior |
| --- | --- |
| Rack | `hjkl` selects nearby modules |
| Selected module | `Enter` enters its controls |
| Controls | `hjkl` moves between controls |
| Selected knob | `Enter` edits; `h/l` adjusts |
| Selected jack | `Enter` starts or completes patching |
| Module movement | `g`, then `hjkl`; `Enter` places |
| History | `u` undoes; `Ctrl-r` redoes |
| Camera | `HJKL` pans; `+/-` zooms |
| Escape | Cancel the current gesture, then back out; at rack level open the menu |

Drag a module's title area to move it and show a faint placement preview. Dragging toward a viewport edge gently pans. Adding a module opens a searchable modal followed by a placement preview beside the selection or under the mouse.

The rack owns pointer capture. Once a knob drag, module move, or cable gesture starts, crossing another target does not change the active gesture. Losing application focus ends capture cleanly.

Use explicit begin, preview, commit, and cancel boundaries. One complete knob drag, slider drag, module move, or cable edit is one undo operation, even when it produces many live updates.

## Component architecture

Use three separate boundaries:

1. Static module definitions describe parameters, ports, and panel geometry.
2. `tui-dispatch` components render borrowed props and emit actions.
3. Audio processors own DSP state and run independently of terminal rendering.

### Module definitions

```rust
trait ModuleDefinition: 'static {
    const KIND: ModuleKind;

    fn spec() -> &'static ModuleSpec;
}

struct ModuleSpec {
    name: &'static str,
    width: u16,
    parameters: &'static [ParamSpec],
    ports: &'static [PortSpec],
    controls: &'static [ControlPlacement],
}

struct ControlPlacement {
    position: LocalPoint,
    kind: ControlKind,
}

enum ControlKind {
    Knob(ParamId),
    Slider(ParamId),
    Switch(ParamId),
    Button(ButtonKind),
    Port(PortId),
    Meter(MeterId),
}
```

`Oscillator`, `Filter`, `Envelope`, and `Sequencer` are concrete module definitions. They compose shared controls rather than each introducing another trait.

`ModulePanel<M: ModuleDefinition>` handles shared faceplate rendering, placement, focus, and control composition. Specialized components, such as a sequencer's `StepGrid`, extend this composition when a generic control layout is insufficient.

### Component tree

```text
SynthUi
  RackViewport
    RackRails
    ModulePanel<Oscillator>
      Knob
      Switch
      InputPort / OutputPort
    ModulePanel<Filter>
      Knob
      InputPort / OutputPort
      Meter
    ModulePanel<Sequencer>
      StepGrid
      Knob
      Button
    CableLayer
    PlacementPreview

  ControlPopover
  ModulePicker         Modal + TextInput + SelectList
  RackMenu             Modal + SelectList
  ValueEditor          Modal + TextInput
```

Use the existing `tui-dispatch::Component<A>` contract: borrowed props provide read-only data, rendering follows those props, and event handling emits actions. Compose the existing `tui-dispatch-components` modal, input, and list widgets for overlays. Opening a menu leaves audio playing.

### Reusable controls

Controls emit local events rather than depending on the entire application state:

```rust
enum ControlEvent {
    BeginEdit,
    SetNormalized(f32),
    CommitEdit,
    CancelEdit,
    Activate,
    BeginPatch,
}

struct KnobProps<'a> {
    spec: &'a ParamSpec,
    value: f32,
    effective_value: Option<f32>,
    interaction: ControlInteraction,
}

impl Component<ControlEvent> for Knob {
    type Props<'a> = KnobProps<'a>;

    // handle_event(...)
    // render(...)
}
```

The parent supplies identity when mapping events:

```text
Knob event
  → ModuleEvent::Parameter(param_id, event)
  → Action::Module(module_id, event)
```

`Slider` shares parameter specifications, adjustment math, and gesture behavior with `Knob`, but uses its own geometry and renderer. `Switch` uses discrete choices. `Button` supports momentary and latched behavior. `InputPort` and `OutputPort` wrap a shared `Jack` renderer.

Avoid a large control trait hierarchy until interchangeable implementations actually need one. Shared math and gesture handling can be ordinary structs and functions. The module catalog can use an enum or explicit registration; do not assume `Component` is a trait-object interface.

### Parameter semantics

`ParamSpec` defines name, units, default, mapping, adjustment behavior, and display formatting. Knobs, sliders, overlays, reset, and direct entry all use the same specification.

```rust
enum ParamScale {
    Linear { min: f32, max: f32 },
    Logarithmic { min: f32, max: f32 },
    Bipolar { extent: f32 },
    Stepped { labels: &'static [&'static str] },
}
```

For example, frequency uses a logarithmic mapping and waveform selection uses discrete positions. Continuous normalized values represent base parameter targets; modulation and DSP smoothing happen in the engine.

### Port semantics

```rust
enum PortDirection { Input, Output }
enum SignalKind { Audio, Control, Gate, Trigger }
```

`PortSpec` declares direction, signal meaning, accepted signal kinds, the unconnected or normalled value, and whether an input accepts one connection or mixes several. Connection validation belongs to the patch model, shared by mouse and keyboard interaction.

## State and audio boundary

The dispatch store owns patch topology, parameter targets, module positions, selection, camera, transport settings, and edit history. Presentation state such as hover timers, render caches, and cable animation must not enter patch history or saved patches.

The audio engine owns oscillator phases, envelope state, filter memory, smoothing, and sample timing.

```rust
trait AudioProcessor: Send {
    fn set_parameter(&mut self, id: ParamId, value: f32);
    fn process(&mut self, block: ProcessBlock<'_>);
}
```

Dispatch processors per block rather than through UI actions per sample. Sequencer timing follows the audio sample clock, not terminal refresh ticks.

- Keep locks, allocation, logging, and reducer dispatch out of the audio callback.
- Send parameter changes through a bounded, nonblocking bridge with an explicit overflow policy.
- Prepare graph changes outside the callback and arrange safe handoff and reclamation outside real-time processing.
- Return bounded meter and oscilloscope snapshots to the UI.
- Smooth parameter changes in the engine without rebuilding the graph for each knob movement.

`cpal` is the proposed audio output backend.

## Performance and representations

Compact data where the domain supports it, without sacrificing useful precision or making hot paths more expensive.

| Data | Proposed representation |
| --- | --- |
| Module and cable identity | Stable generational handles to reject stale references after deletion |
| Parameter and port indices | Small integer newtypes, such as `u16` |
| Independent control flags | Bitflags |
| Sequencer gates and suitable selection sets | Bitsets |
| Discrete choices | Small enums or integers |
| Continuous parameters and DSP samples | `f32` |
| Rack positions | Signed coordinates, separate from terminal `Rect` |

Keep continuous knob values as `f32` initially. Quantized or packed storage may suit snapshots and large step grids once precision requirements are defined. Smaller storage alone does not guarantee faster processing; account for alignment, conversion cost, and actual workloads.

Rendering and simulation priorities:

- Keep module descriptions static and borrow them in component props.
- Cache static faceplates and reusable control glyphs.
- Cull modules outside the viewport; handle cables whose spans remain visible even when endpoints are off-screen.
- Render only the visible region rather than allocating a buffer for the whole rack.
- Reuse render buffers, cable particles, and geometry storage.
- Cap wire simulation work and sleep settled cables. Honor reduced-motion settings.
- Avoid rebuilding component trees or allocating callbacks and formatted strings unnecessarily on every frame.
- Profile representative patches before adding more packing or specialized data structures.

## Supporting behavior

- Duplicate and delete modules, with undo.
- Save, load, and autosave patches; exclude transient presentation state from patch files.
- Provide a master output module with level, clipping indication, and an immediate mute command.
- Start with a monophonic graph and reject feedback cycles until their timing semantics are explicitly supported.

## First playable patch

Start with an oscillator, filter, amplifier, output, ADSR envelope, LFO, and a 16-step sequencer. Include patchable modulation and a small oscilloscope.

The first useful milestone is to hear a sequence, adjust filter cutoff, and patch an LFO into that cutoff while playback continues smoothly. Use it to validate fixed control geometry, readable hover labels, cable interaction, undo gestures, and the UI/audio boundary.
