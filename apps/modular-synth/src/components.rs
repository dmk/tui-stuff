//! Fixed rack-space primitives. Components know props, never the dispatch store.
use crate::{
    action::ControlEvent,
    midi::{MidiClip, MidiSource},
    model::*,
    monitor::Display,
    state::Camera,
};
use crossterm::event::{KeyCode, KeyModifiers, MouseEventKind};
use ratatui::{
    layout::Rect,
    style::{Color, Style},
    Frame,
};
use tui_dispatch::{Component, EventKind};

pub const BACKGROUND: Color = Color::Rgb(18, 20, 23);
pub const PANEL: Color = Color::Rgb(37, 40, 43);
pub const PANEL_SELECTED: Color = Color::Rgb(41, 45, 47);
pub const TEXT: Color = Color::Rgb(222, 224, 222);
pub const MUTED: Color = Color::Rgb(143, 149, 151);
pub const SURFACE: Color = Color::Rgb(39, 42, 49);
pub const CABLE_COLORS: [Color; 5] = [
    Color::Rgb(198, 133, 113),
    Color::Rgb(125, 174, 155),
    Color::Rgb(168, 151, 197),
    Color::Rgb(198, 177, 119),
    Color::Rgb(119, 163, 192),
];
pub fn color(rgb: (u8, u8, u8)) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}
pub fn dim(c: Color, factor: f32) -> Color {
    match c {
        Color::Rgb(r, g, b) => Color::Rgb(
            (r as f32 * factor) as u8,
            (g as f32 * factor) as u8,
            (b as f32 * factor) as u8,
        ),
        _ => c,
    }
}

#[derive(Clone, Copy)]
pub struct View {
    pub camera: Camera,
    pub clip: Rect,
}
impl View {
    pub fn screen(self, p: Point) -> (i32, i32) {
        let p = self.camera.screen(p);
        (
            p.x.round() as i32 + self.clip.x as i32,
            p.y.round() as i32 + self.clip.y as i32,
        )
    }
    pub fn put(self, f: &mut Frame, p: Point, ch: char, fg: Color) {
        let (x, y) = self.screen(p);
        screen_put(f, self.clip, x, y, ch, fg);
    }
    pub fn text(self, f: &mut Frame, p: Point, text: &str, fg: Color) {
        if self.camera.scale() < 0.999 {
            return;
        }
        let (x, y) = self.screen(p);
        for (i, ch) in text.chars().enumerate() {
            screen_put(f, self.clip, x + i as i32, y, ch, fg);
        }
    }
    pub fn fill(self, f: &mut Frame, p: Point, width: i32, height: i32, bg: Color) {
        let (x, y) = self.screen(p);
        let (r, b) = self.screen(Point::new(p.x + width as f32, p.y + height as f32));
        for sy in y.max(self.clip.y as i32)..b.min(self.clip.bottom() as i32) {
            for sx in x.max(self.clip.x as i32)..r.min(self.clip.right() as i32) {
                f.buffer_mut()[(sx as u16, sy as u16)]
                    .set_char(' ')
                    .set_bg(bg);
            }
        }
    }
}
pub fn screen_put(f: &mut Frame, clip: Rect, x: i32, y: i32, ch: char, fg: Color) {
    if x >= clip.x as i32
        && y >= clip.y as i32
        && x < clip.right() as i32
        && y < clip.bottom() as i32
    {
        f.buffer_mut()[(x as u16, y as u16)].set_char(ch).set_fg(fg);
    }
}
pub fn screen_text(f: &mut Frame, clip: Rect, x: i32, y: i32, text: &str, fg: Color) {
    for (i, ch) in text.chars().enumerate() {
        screen_put(f, clip, x + i as i32, y, ch, fg);
    }
}
// Two square pixels per terminal cell. Adjacent filled halves form a solid
// surface rather than a mixture of dotted Braille and full-block glyphs.
fn half_cell(f: &mut Frame, clip: Rect, x: i32, y: i32, top: Option<Color>, bottom: Option<Color>) {
    if x < clip.x as i32
        || y < clip.y as i32
        || x >= clip.right() as i32
        || y >= clip.bottom() as i32
    {
        return;
    }
    if top.is_none() && bottom.is_none() {
        return;
    }
    let cell = &mut f.buffer_mut()[(x as u16, y as u16)];
    let background = cell.bg;
    let (top, bottom) = (top.unwrap_or(background), bottom.unwrap_or(background));
    if top == bottom {
        cell.set_char(' ').set_bg(top);
    } else {
        cell.set_char('▀').set_fg(top).set_bg(bottom);
    }
}
#[derive(Clone, Copy, Default)]
pub struct ControlInteraction(u8);
impl ControlInteraction {
    pub fn new(focused: bool, hovered: bool, editing: bool) -> Self {
        Self(focused as u8 | (hovered as u8) << 1 | (editing as u8) << 2)
    }
    pub fn active(self) -> bool {
        self.0 != 0
    }
}
pub struct ParameterProps<'a> {
    pub spec: &'a ParamSpec,
    pub value: f32,
    pub interaction: ControlInteraction,
    pub view: View,
    pub origin: Point,
    pub accent: Color,
}
pub type KnobProps<'a> = ParameterProps<'a>;
pub struct Knob;
pub struct Slider;
pub struct Switch;
fn parameter_event(event: &EventKind, p: &ParameterProps<'_>) -> Option<ControlEvent> {
    if !p.interaction.active() {
        return None;
    }
    let (delta, fine) = match event {
        EventKind::Key(k) => {
            let direction = match k.code {
                KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('j') | KeyCode::Down => -1.,
                KeyCode::Char('l') | KeyCode::Right | KeyCode::Char('k') | KeyCode::Up => 1.,
                KeyCode::Enter => return Some(ControlEvent::CommitEdit),
                KeyCode::Esc => return Some(ControlEvent::CancelEdit),
                _ => return None,
            };
            (direction * 0.01, k.modifiers.contains(KeyModifiers::SHIFT))
        }
        EventKind::Mouse(m) => match m.kind {
            MouseEventKind::ScrollUp => (0.02, m.modifiers.contains(KeyModifiers::SHIFT)),
            MouseEventKind::ScrollDown => (-0.02, m.modifiers.contains(KeyModifiers::SHIFT)),
            _ => return None,
        },
        EventKind::Scroll {
            delta, modifiers, ..
        } => (
            *delta as f32 * 0.02,
            modifiers.contains(KeyModifiers::SHIFT),
        ),
        _ => return None,
    };
    let amount = match p.spec.scale {
        ParamScale::Stepped { labels } => {
            delta.signum() / labels.len().saturating_sub(1).max(1) as f32
        }
        _ if p.spec.quantum > 0. => delta.signum() * p.spec.quantum,
        _ => {
            if fine {
                delta.signum() * 0.001
            } else {
                delta
            }
        }
    };
    Some(ControlEvent::SetNormalized(
        (p.value + amount).clamp(0., 1.),
    ))
}
pub const fn dot_bit(x: usize, y: usize) -> u8 {
    [[1, 8], [2, 16], [4, 32], [64, 128]][y % 4][x % 2]
}
// Each half cell is approximately square. Blend the edge and the inlaid
// pointer at this resolution so the dial stays round throughout its sweep.
fn blend(from: Color, to: Color, amount: f32) -> Color {
    let (Color::Rgb(r, g, b), Color::Rgb(rr, gg, bb)) = (from, to) else {
        return from;
    };
    let t = amount.clamp(0., 1.);
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color::Rgb(channel(r, rr), channel(g, gg), channel(b, bb))
}

impl Component<ControlEvent> for Knob {
    type Props<'a> = KnobProps<'a>;
    fn handle_event(
        &mut self,
        e: &EventKind,
        p: Self::Props<'_>,
    ) -> impl IntoIterator<Item = ControlEvent> {
        parameter_event(e, &p)
    }
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        const EDGE_RADIUS: f32 = 4.65;
        if p.view.camera.scale() < 0.999 {
            return;
        }
        let (x, y) = p.view.screen(p.origin);
        let angle = (-225. + 270. * p.value.clamp(0., 1.)).to_radians();
        let (dy, dx) = angle.sin_cos();
        let active = p.interaction.active();
        let pointer = if active {
            p.accent
        } else {
            Color::Rgb(237, 230, 209)
        };
        for row in 0..5 {
            for col in 0..9 {
                let (sx, sy) = (x + col, y + row);
                if sx < i32::from(p.view.clip.x)
                    || sy < i32::from(p.view.clip.y)
                    || sx >= i32::from(p.view.clip.right())
                    || sy >= i32::from(p.view.clip.bottom())
                {
                    continue;
                }
                let u = col as f32 - 4.;
                let v = (row * 2) as f32 - 4.5;
                let radii = [u.hypot(v), u.hypot(v + 1.)];
                if radii[0].min(radii[1]) >= EDGE_RADIUS {
                    continue;
                }
                let panel = f.buffer_mut()[(sx as u16, sy as u16)].bg;
                let sample = |v: f32, radius: f32| {
                    let light = (0.48 - 0.07 * u - 0.09 * v).clamp(0., 1.);
                    let rim = blend(Color::Rgb(22, 25, 29), Color::Rgb(126, 138, 142), light);
                    let face = blend(Color::Rgb(43, 49, 54), Color::Rgb(71, 79, 84), light);
                    let cap = blend(rim, face, 3.9 - radius);
                    let along = (u * dx + v * dy).clamp(1.0, 3.0);
                    let distance = (u - along * dx).hypot(v - along * dy);
                    let cap = blend(cap, pointer, 1.12 - distance);
                    blend(panel, cap, EDGE_RADIUS - radius)
                };
                half_cell(
                    f,
                    p.view.clip,
                    sx,
                    sy,
                    Some(sample(v, radii[0])),
                    Some(sample(v + 1., radii[1])),
                );
            }
        }
        let label = match p.spec.name {
            "Gate length" => "Gate",
            other => other,
        };
        screen_text(
            f,
            p.view.clip,
            x + (9 - label.chars().count() as i32) / 2,
            y + 5,
            label,
            if p.interaction.active() {
                p.accent
            } else {
                MUTED
            },
        );
    }
}
impl Component<ControlEvent> for Slider {
    type Props<'a> = ParameterProps<'a>;
    fn handle_event(
        &mut self,
        e: &EventKind,
        p: Self::Props<'_>,
    ) -> impl IntoIterator<Item = ControlEvent> {
        parameter_event(e, &p)
    }
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        if p.view.camera.scale() < 0.999 {
            return;
        }
        let y = (4. - p.value * 4.).round() as i32;
        for row in 0..5 {
            p.view.put(
                f,
                Point::new(p.origin.x + 3., p.origin.y + row as f32),
                '│',
                Color::Rgb(88, 96, 100),
            );
            p.view.put(
                f,
                Point::new(p.origin.x + 1., p.origin.y + row as f32),
                '─',
                Color::Rgb(55, 62, 66),
            );
        }
        let (x0, y0) = p.view.screen(p.origin);
        for col in 1..6 {
            half_cell(
                f,
                p.view.clip,
                x0 + col,
                y0 + y,
                Some(Color::Rgb(133, 142, 146)),
                Some(Color::Rgb(73, 81, 87)),
            );
        }
        screen_put(f, p.view.clip, x0 + 3, y0 + y, '═', p.accent);
        p.view.text(
            f,
            Point::new(p.origin.x, p.origin.y + 5.),
            p.spec.name,
            MUTED,
        );
    }
}
impl Component<ControlEvent> for Switch {
    type Props<'a> = ParameterProps<'a>;
    fn handle_event(
        &mut self,
        e: &EventKind,
        p: Self::Props<'_>,
    ) -> impl IntoIterator<Item = ControlEvent> {
        parameter_event(e, &p)
    }
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        if p.view.camera.scale() < 0.999 {
            return;
        }
        let position = (p.value * 3.).round() as usize;
        for i in 0..4 {
            p.view.text(
                f,
                Point::new(p.origin.x + i as f32 * 2., p.origin.y),
                ["∿", "╱", "⊓", "△"][i],
                if i == position { p.accent } else { MUTED },
            );
        }
        p.view.text(
            f,
            Point::new(p.origin.x, p.origin.y + 2.),
            &p.spec.label(p.value),
            MUTED,
        );
        for i in 0..7 {
            p.view.put(
                f,
                Point::new(p.origin.x + i as f32, p.origin.y + 1.),
                if i == position * 2 { '▴' } else { '─' },
                if i == position * 2 {
                    p.accent
                } else {
                    Color::Rgb(67, 74, 78)
                },
            );
        }
    }
}
pub struct Button;
pub struct ButtonProps<'a> {
    pub view: View,
    pub origin: Point,
    pub active: bool,
    pub focused: bool,
    pub label: &'a str,
    pub accent: Color,
}
impl Component<ControlEvent> for Button {
    type Props<'a> = ButtonProps<'a>;
    fn handle_event(
        &mut self,
        e: &EventKind,
        _: Self::Props<'_>,
    ) -> impl IntoIterator<Item = ControlEvent> {
        matches!(e,EventKind::Key(k)if k.code==KeyCode::Enter).then_some(ControlEvent::Activate)
    }
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        if p.view.camera.scale() < 0.999 {
            return;
        }
        let (x, y) = p.view.screen(p.origin);
        let face = if p.active {
            dim(p.accent, 0.65)
        } else {
            Color::Rgb(58, 64, 69)
        };
        for col in 1..6 {
            half_cell(
                f,
                p.view.clip,
                x + col,
                y,
                Some(dim(face, 1.35)),
                Some(face),
            );
            half_cell(
                f,
                p.view.clip,
                x + col,
                y + 1,
                Some(face),
                Some(dim(face, 0.65)),
            );
        }
        screen_put(
            f,
            p.view.clip,
            x + 3,
            y,
            '●',
            if p.active {
                p.accent
            } else {
                Color::Rgb(30, 35, 39)
            },
        );
        p.view.text(
            f,
            Point::new(p.origin.x, p.origin.y + 2.),
            p.label,
            if p.focused { p.accent } else { MUTED },
        );
    }
}
pub struct Jack;
pub struct InputPort;
pub struct OutputPort;
pub struct JackProps<'a> {
    pub spec: &'a PortSpec,
    pub view: View,
    pub origin: Point,
    pub cable_color: Option<Color>,
    pub focused: bool,
    pub accent: Color,
}
impl Component<ControlEvent> for Jack {
    type Props<'a> = JackProps<'a>;
    fn handle_event(
        &mut self,
        e: &EventKind,
        _: Self::Props<'_>,
    ) -> impl IntoIterator<Item = ControlEvent> {
        matches!(e,EventKind::Key(k)if k.code==KeyCode::Enter).then_some(ControlEvent::BeginPatch)
    }
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        let ink = if p.focused { p.accent } else { MUTED };
        p.view.text(f, p.origin, p.spec.name, ink);
        p.view.put(
            f,
            Point::new(p.origin.x + 3., p.origin.y + 1.),
            if p.cable_color.is_some() {
                '●'
            } else {
                '○'
            },
            p.cable_color.unwrap_or(ink),
        );
        if let Some(plug) = p.cable_color {
            p.view
                .put(f, Point::new(p.origin.x + 3., p.origin.y + 2.), '│', plug);
        }
    }
}
macro_rules! jack_wrapper{($($name:ident),*)=>{$(impl Component<ControlEvent> for $name{
    type Props<'a>=JackProps<'a>;
    fn render(&mut self,f:&mut Frame,a:Rect,p:Self::Props<'_>){Jack.render(f,a,p);}
})*};}
jack_wrapper!(InputPort, OutputPort);

pub struct Meter;
pub struct MeterProps {
    pub view: View,
    pub origin: Point,
    pub peak: f32,
    pub muted: bool,
}
impl Component<ControlEvent> for Meter {
    type Props<'a> = MeterProps;
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        let level = (p.peak * 16.).clamp(0., 6.) as i32;
        for row in 0..6 {
            p.view.text(
                f,
                Point::new(p.origin.x + 1., p.origin.y + row as f32),
                "━━",
                if !p.muted && 5 - row < level {
                    if row == 0 {
                        CABLE_COLORS[0]
                    } else {
                        CABLE_COLORS[1]
                    }
                } else {
                    Color::Rgb(62, 68, 73)
                },
            );
        }
        p.view.text(
            f,
            Point::new(p.origin.x, p.origin.y + 6.),
            if p.peak >= 0.975 { "CLIP" } else { "LEVEL" },
            if p.peak >= 0.975 {
                CABLE_COLORS[0]
            } else {
                MUTED
            },
        );
    }
}
pub struct StepGrid;
pub struct StepGridProps<'a> {
    pub module: &'a Module,
    pub view: View,
    pub origin: Point,
    pub step: usize,
    pub selected: Option<u8>,
    pub accent: Color,
}
impl Component<ControlEvent> for StepGrid {
    type Props<'a> = StepGridProps<'a>;
    fn render(&mut self, f: &mut Frame, _: Rect, p: Self::Props<'_>) {
        if p.view.camera.scale() < 0.999 {
            return;
        }
        for step in 0..16 {
            let x = p.origin.x + (step % 8) as f32 * 4.;
            let y = p.origin.y + (step / 8) as f32 * 4.;
            let on = p.module.gates & (1 << step) != 0;
            let active = step == p.step;
            let ink = if p.selected == Some(step as u8) {
                TEXT
            } else if on {
                p.accent
            } else {
                MUTED
            };
            p.view.text(
                f,
                Point::new(x, y),
                if active {
                    " ● "
                } else if on {
                    " ▪ "
                } else {
                    " · "
                },
                if active { p.accent } else { dim(ink, 0.7) },
            );
            let note = (p.module.values[2 + step] * 24.).round() as usize;
            const NOTES: [&str; 12] = [
                "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
            ];
            // Pitch is relative to A; use the oscillator's nominal 110 Hz tonic.
            let name = NOTES[(note + 9) % 12];
            let label = format!("{name}{}", 2 + (note + 9) / 12);
            p.view.text(f, Point::new(x, y + 1.), &label, ink);
            p.view.text(
                f,
                Point::new(x, y + 2.),
                &format!("{:02}", step + 1),
                dim(MUTED, 0.8),
            );
        }
    }
}

pub struct PanelProps<'a> {
    pub module: &'a Module,
    pub patch: &'a Patch,
    pub view: View,
    pub selected: bool,
    pub focused: Option<usize>,
    pub hovered: Option<usize>,
    pub editing: Option<usize>,
    pub peak: f32,
    pub muted: bool,
    pub playing: bool,
    pub step: usize,
    pub step_cursor: u8,
    pub transport_us: u64,
    pub monitor: &'a Display,
    pub scope: Option<&'a crate::monitor::ScopeDisplay>,
    pub foreground_knobs: &'a mut Vec<KnobProps<'static>>,
}
pub struct ModulePanel<M: ModuleDefinition>(std::marker::PhantomData<M>);
impl<M: ModuleDefinition> Default for ModulePanel<M> {
    fn default() -> Self {
        Self(std::marker::PhantomData)
    }
}
impl<M: ModuleDefinition> Component<crate::action::ModuleEvent> for ModulePanel<M> {
    type Props<'a> = PanelProps<'a>;
    fn render(&mut self, f: &mut Frame, a: Rect, p: Self::Props<'_>) {
        render_panel(f, a, p, M::spec());
    }
}
pub fn render_panel(f: &mut Frame, area: Rect, p: PanelProps<'_>, spec: &ModuleSpec) {
    let origin = p.module.origin();
    let view = p.view;
    let accent = color(spec.accent);
    view.fill(
        f,
        origin,
        spec.width as i32,
        RACK_HEIGHT,
        if p.selected { PANEL_SELECTED } else { PANEL },
    );
    let (x, y) = view.screen(origin);
    if view.camera.scale() < 0.999 {
        let width = (spec.width as f32 * view.camera.scale()).round() as usize;
        let short = spec
            .name
            .chars()
            .take(width.saturating_sub(2))
            .collect::<String>();
        screen_text(f, area, x + 1, y + 1, &short, accent);
        for c in spec
            .controls
            .iter()
            .filter(|c| matches!(c.kind, ControlKind::Port(_)))
        {
            view.put(
                f,
                Point::new(origin.x + c.x as f32 + 3., origin.y + c.y as f32 + 1.),
                '●',
                accent,
            );
        }
        return;
    }
    view.text(
        f,
        Point::new(origin.x + 2., origin.y + 1.),
        spec.name,
        accent,
    );
    let identity = format!("{:02}", p.module.id.0);
    view.text(
        f,
        Point::new(
            origin.x + spec.width as f32 - identity.len() as f32 - 2.,
            origin.y + 2.,
        ),
        &identity,
        dim(MUTED, 0.55),
    );
    for screw_x in [1., spec.width as f32 - 2.] {
        view.put(
            f,
            Point::new(origin.x + screw_x, origin.y + 23.),
            '⊙',
            dim(MUTED, 0.45),
        );
    }
    for (index, c) in spec.controls.iter().enumerate() {
        let o = Point::new(origin.x + c.x as f32, origin.y + c.y as f32);
        let interaction = ControlInteraction::new(
            p.focused == Some(index),
            p.hovered == Some(index),
            p.editing == Some(index),
        );
        match c.kind {
            ControlKind::Knob(id) | ControlKind::Slider(id) | ControlKind::Switch(id) => {
                let props = ParameterProps {
                    spec: &spec.parameters[id.0 as usize],
                    value: p.module.values[id.0 as usize],
                    interaction,
                    view,
                    origin: o,
                    accent,
                };
                match c.kind {
                    ControlKind::Knob(_) if interaction.active() => p.foreground_knobs.push(props),
                    ControlKind::Knob(_) => Knob.render(f, area, props),
                    ControlKind::Slider(_) => Slider.render(f, area, props),
                    _ => Switch.render(f, area, props),
                }
            }
            ControlKind::Port(id) => {
                let endpoint = Endpoint {
                    module: p.module.id,
                    port: id,
                };
                let props = JackProps {
                    spec: &spec.ports[id.0 as usize],
                    view,
                    origin: o,
                    cable_color: p
                        .patch
                        .cables
                        .iter()
                        .rev()
                        .find(|c| c.from == endpoint || c.to == endpoint)
                        .map(|c| CABLE_COLORS[c.color as usize % CABLE_COLORS.len()]),
                    focused: interaction.active(),
                    accent,
                };
                if props.spec.direction == PortDirection::Input {
                    InputPort.render(f, area, props);
                } else {
                    OutputPort.render(f, area, props);
                }
            }
            ControlKind::Button(button) => {
                let (label, active) = match button {
                    ButtonKind::Run => ("RUN", p.playing),
                    ButtonKind::Mute => ("MUTE", p.muted),
                    ButtonKind::LoadMidi => ("LOAD", false),
                    ButtonKind::MidiPart => ("PART", false),
                    ButtonKind::MidiDevice => ("DEVICE", p.module.midi.is_some()),
                    ButtonKind::Toggle(id) => (
                        spec.parameters[id.0 as usize].name,
                        p.module.values[id.0 as usize] >= 0.5,
                    ),
                };
                Button.render(
                    f,
                    area,
                    ButtonProps {
                        view,
                        origin: o,
                        active,
                        focused: interaction.active(),
                        label,
                        accent,
                    },
                );
            }
            ControlKind::Meter => Meter.render(
                f,
                area,
                MeterProps {
                    view,
                    origin: o,
                    peak: p.peak,
                    muted: p.muted,
                },
            ),
            ControlKind::Steps => StepGrid.render(
                f,
                area,
                StepGridProps {
                    module: p.module,
                    view,
                    origin: o,
                    step: p.step,
                    selected: interaction.active().then_some(p.step_cursor),
                    accent,
                },
            ),
        }
    }
    match p.module.kind {
        ModuleKind::Output => {
            const LEVEL_COLORS: [Color; 3] = [
                Color::Rgb(90, 202, 127),
                Color::Rgb(240, 204, 77),
                Color::Rgb(238, 90, 82),
            ];
            const BLOCKS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
            view.fill(
                f,
                Point::new(origin.x + 2., origin.y + 15.),
                18,
                4,
                BACKGROUND,
            );
            for (i, level) in p.monitor.bands.iter().enumerate() {
                let height = (level * 24.).round() as i32;
                for (row, color) in LEVEL_COLORS.into_iter().enumerate() {
                    let glyph = BLOCKS[(height - row as i32 * 8).clamp(0, 8) as usize];
                    for col in 0..2 {
                        view.put(
                            f,
                            Point::new(
                                origin.x + 3. + (2 * i + col) as f32,
                                origin.y + 17. - row as f32,
                            ),
                            glyph,
                            color,
                        );
                    }
                }
            }
            view.text(
                f,
                Point::new(origin.x + 3., origin.y + 18.),
                "63Hz          8k",
                MUTED,
            );
        }
        ModuleKind::Oscillograph => {
            let gain = spec.parameters[1].scale.physical(p.module.values[1]);
            let samples = p.scope.map_or(&[][..], |scope| scope.samples.as_slice());
            let trace = if samples.is_empty() {
                &[0.][..]
            } else {
                samples
            };
            draw_trace(f, view, origin, trace, gain, accent);
            if let Some(scope) = p.scope {
                view.text(
                    f,
                    Point::new(origin.x + 2., origin.y + 4.),
                    scope.status,
                    MUTED,
                );
            }
        }
        ModuleKind::MidiFile => {
            if let Some(MidiSource::File(clip)) = &p.module.midi {
                let looping = p.module.values[0] >= 0.5;
                midi_roll(
                    f,
                    view,
                    origin,
                    clip,
                    p.playing.then_some(p.transport_us),
                    looping,
                    accent,
                );
            } else {
                view.fill(
                    f,
                    Point::new(origin.x + 2., origin.y + 5.),
                    36,
                    8,
                    BACKGROUND,
                );
                view.text(
                    f,
                    Point::new(origin.x + 4., origin.y + 8.),
                    "Load a MIDI file",
                    MUTED,
                );
            }
        }
        ModuleKind::MidiIn => {
            let device = match &p.module.midi {
                Some(MidiSource::Device(device)) => device.name.as_str(),
                _ => "Choose a MIDI input",
            };
            view.text(
                f,
                Point::new(origin.x + 2., origin.y + 13.),
                &device.chars().take(30).collect::<String>(),
                MUTED,
            );
        }
        _ => {}
    }
}

fn midi_roll(
    f: &mut Frame,
    view: View,
    origin: Point,
    clip: &MidiClip,
    playhead: Option<u64>,
    looping: bool,
    accent: Color,
) {
    const COLS: usize = 36;
    const ROWS: usize = 8;
    let part = clip.part();
    let duration = clip.song.duration;
    let title: String = clip.song.name.chars().take(COLS).collect();
    let label: String = part.label().chars().take(COLS).collect();
    view.text(f, Point::new(origin.x + 2., origin.y + 3.), &title, TEXT);
    view.text(f, Point::new(origin.x + 2., origin.y + 4.), &label, MUTED);
    let top = Point::new(origin.x + 2., origin.y + 5.);
    view.fill(f, top, COLS as i32, ROWS as i32, BACKGROUND);

    let keys: [Option<u8>; COLS] = std::array::from_fn(|column| {
        let start = column as u64 * duration / COLS as u64;
        let end = (column + 1) as u64 * duration / COLS as u64;
        let events = &part.events;
        let index = events.partition_point(|event| event.at <= start);
        index
            .checked_sub(1)
            .and_then(|i| events[i].note)
            .or_else(|| {
                events
                    .get(index)
                    .filter(|event| event.at < end)
                    .and_then(|event| event.note)
            })
            .map(|note| note.key)
    });
    let lowest = keys.iter().flatten().copied().min().unwrap_or(0);
    let pitch_range = keys
        .iter()
        .flatten()
        .copied()
        .max()
        .unwrap_or(lowest)
        .saturating_sub(lowest);
    let rows = (ROWS - 1) as u8;
    let span = pitch_range.max(rows);
    let padding = (span - pitch_range) / 2;
    let cursor = playhead.map(|elapsed| {
        let position = if looping {
            elapsed % duration
        } else {
            elapsed.min(duration - 1)
        };
        (position * COLS as u64 / duration) as usize
    });
    for (column, key) in keys.into_iter().enumerate() {
        let x = top.x + column as f32;
        let current = cursor == Some(column);
        if current {
            for row in 0..ROWS {
                view.put(f, Point::new(x, top.y + row as f32), '│', dim(accent, 0.62));
            }
        }
        if let Some(key) = key {
            let pitch = usize::from(key - lowest + padding);
            let row = ROWS - 1 - pitch * (ROWS - 1) / usize::from(span);
            view.put(
                f,
                Point::new(x, top.y + row as f32),
                if current { '█' } else { '━' },
                accent,
            );
        }
    }
}

fn draw_trace(f: &mut Frame, view: View, origin: Point, samples: &[f32], gain: f32, accent: Color) {
    const COLS: usize = 60;
    const ROWS: usize = 10;
    const DOTS: [[u8; 4]; 2] = [[1, 2, 4, 64], [8, 16, 32, 128]];
    let top = Point::new(origin.x + 2., origin.y + 5.);
    view.fill(f, top, COLS as i32, ROWS as i32, BACKGROUND);
    let y =
        |v: f32| ((1. - (v * gain).clamp(-1., 1.)) * (ROWS * 4 - 1) as f32 * 0.5).round() as usize;
    let mut cells = [[0u8; COLS]; ROWS];
    let mut prev = y(samples[0]);
    for x in 0..COLS * 2 {
        let start = x * samples.len() / (COLS * 2);
        let end = ((x + 1) * samples.len() / (COLS * 2)).max(start + 1);
        let (mut low, mut high) = (prev, prev);
        for &sample in &samples[start..end] {
            prev = y(sample);
            low = low.min(prev);
            high = high.max(prev);
        }
        for py in low..=high {
            cells[py / 4][x / 2] |= DOTS[x % 2][py % 4];
        }
    }
    for (row, line) in cells.iter().enumerate() {
        for (col, &bits) in line.iter().enumerate() {
            if bits != 0 {
                view.put(
                    f,
                    Point::new(top.x + col as f32, top.y + row as f32),
                    char::from_u32(0x2800 + bits as u32).unwrap(),
                    accent,
                );
            }
        }
    }
}

pub fn module_panel(f: &mut Frame, area: Rect, p: PanelProps<'_>) {
    use crate::catalog::*;
    match p.module.kind {
        ModuleKind::Oscillator => ModulePanel::<Oscillator>::default().render(f, area, p),
        ModuleKind::Filter => ModulePanel::<Filter>::default().render(f, area, p),
        ModuleKind::Amplifier => ModulePanel::<Amplifier>::default().render(f, area, p),
        ModuleKind::Envelope => ModulePanel::<Envelope>::default().render(f, area, p),
        ModuleKind::Lfo => ModulePanel::<Lfo>::default().render(f, area, p),
        ModuleKind::Sequencer => ModulePanel::<Sequencer>::default().render(f, area, p),
        ModuleKind::Oscillograph => ModulePanel::<Oscillograph>::default().render(f, area, p),
        ModuleKind::Output => ModulePanel::<Output>::default().render(f, area, p),
        ModuleKind::MidiFile => ModulePanel::<MidiFile>::default().render(f, area, p),
        ModuleKind::Delay => ModulePanel::<Delay>::default().render(f, area, p),
        ModuleKind::Clock => ModulePanel::<Clock>::default().render(f, area, p),
        ModuleKind::Noise => ModulePanel::<Noise>::default().render(f, area, p),
        ModuleKind::MidiIn => ModulePanel::<MidiIn>::default().render(f, area, p),
    }
}

#[derive(Clone, Copy)]
struct DotCell {
    bits: u8,
    wire: u64,
    color: Color,
}
#[derive(Default)]
pub struct CableLayer {
    cells: Vec<DotCell>,
    width: usize,
    height: usize,
}
impl CableLayer {
    pub fn clear(&mut self, area: Rect) {
        self.width = area.width as usize;
        self.height = area.height as usize;
        self.cells.resize(
            self.width * self.height,
            DotCell {
                bits: 0,
                wire: 0,
                color: TEXT,
            },
        );
        self.cells.fill(DotCell {
            bits: 0,
            wire: 0,
            color: TEXT,
        });
    }
    /// Sample the rope on the terminal's 2×4 Braille grid. At crossings the
    /// upper cable owns the cell, keeping independent paths visually distinct.
    pub fn stroke(&mut self, a: Point, b: Point, ink: Color, wire: u64) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        if ![a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite())
            || self.width == 0
            || self.height == 0
        {
            return;
        }
        let (mut enter, mut leave) = (0_f32, 1_f32);
        for (p, q) in [
            (-dx, a.x),
            (dx, self.width as f32 - 0.001 - a.x),
            (-dy, a.y),
            (dy, self.height as f32 - 0.001 - a.y),
        ] {
            if p == 0. {
                if q < 0. {
                    return;
                }
            } else {
                let t = q / p;
                if p < 0. {
                    enter = enter.max(t);
                } else {
                    leave = leave.min(t);
                }
            }
        }
        if enter > leave {
            return;
        }
        let start = Point::new(a.x + dx * enter, a.y + dy * enter);
        let end = Point::new(a.x + dx * leave, a.y + dy * leave);
        let count = (((end.x - start.x).abs() * 2.)
            .max((end.y - start.y).abs() * 4.)
            .ceil() as usize
            * 2)
        .max(1);
        for i in 0..=count {
            let t = i as f32 / count as f32;
            let x = ((start.x + (end.x - start.x) * t) * 2.).floor() as i32;
            let y = ((start.y + (end.y - start.y) * t) * 4.).floor() as i32;
            if x < 0 || y < 0 || x / 2 >= self.width as i32 || y / 4 >= self.height as i32 {
                continue;
            }
            let cell = &mut self.cells[y as usize / 4 * self.width + x as usize / 2];
            if cell.wire != wire {
                cell.bits = 0;
                cell.wire = wire;
            }
            cell.bits |= dot_bit(x as usize, y as usize);
            cell.color = ink;
        }
    }
    pub fn render(&self, f: &mut Frame, area: Rect) {
        for y in 0..self.height {
            for x in 0..self.width {
                let c = self.cells[y * self.width + x];
                if c.bits == 0 {
                    continue;
                }
                let cell = &mut f.buffer_mut()[(area.x + x as u16, area.y + y as u16)];
                let glyph = char::from_u32(0x2800 + c.bits as u32).unwrap();
                cell.set_char(glyph).set_fg(c.color);
            }
        }
    }
}

pub fn fill_screen(f: &mut Frame, area: Rect, bg: Color) {
    f.render_widget(ratatui::widgets::Clear, area);
    f.render_widget(
        ratatui::widgets::Block::default().style(Style::default().bg(bg)),
        area,
    );
}
