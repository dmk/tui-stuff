use crate::{
    action::{Action, ControlEvent, ModuleEvent},
    audio::Shared,
    components::*,
    midi::MidiSource,
    model::*,
    monitor::{ScopeDisplay, Sweep},
    state::{AppState, Overlay},
};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{layout::Rect, style::Color, text::Line, Frame};
use std::{
    collections::HashMap,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};
use tui_dispatch::Component;
use tui_dispatch_components::{
    BaseStyle, Modal, ModalBehavior, ModalProps, ModalStyle, Padding, SelectList,
    SelectListBehavior, SelectListProps, SelectListStyle, TextInput, TextInputProps,
};

const MENU: &[&str] = &[
    "Add module",
    "Save patch",
    "Load patch",
    "Fit patch",
    "Frame selected",
    "Play / stop",
    "Mute / unmute",
    "Show / hide cables",
    "Reduce / restore motion",
    "Starter patch",
    "Controls",
    "Quit",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub module: ModuleId,
    pub control: Option<usize>,
    pub title: bool,
    pub step: Option<u8>,
}
#[derive(Clone, Copy)]
enum Capture {
    Parameter {
        module: ModuleId,
        param: ParamId,
        start: Point,
        value: f32,
    },
    Move {
        module: ModuleId,
        start: Point,
        x: i32,
        row: i32,
    },
    Pan {
        start: Point,
        x: f32,
        y: f32,
    },
    Cable,
}
const PARTICLES: usize = 21;
const PLUG_LEAD: f32 = 2.;
struct Rope {
    positions: [Point; PARTICLES],
    previous: [Point; PARTICLES],
    a: Point,
    b: Point,
    rest: f32,
    awake: u16,
}
impl Rope {
    fn new(a: Point, b: Point) -> Self {
        let length = ((b.x - a.x).powi(2) + ((b.y - a.y) * 2.).powi(2)).sqrt();
        let positions = std::array::from_fn(|i| {
            if i == 0 {
                return a;
            }
            if i == PARTICLES - 1 {
                return b;
            }
            let t = (i - 1) as f32 / (PARTICLES - 3) as f32;
            Point::new(
                a.x + (b.x - a.x) * t,
                a.y + PLUG_LEAD + (b.y - a.y) * t + 4. * t * (1. - t) * (length * 0.1 + 2.),
            )
        });
        let rest = positions[1..PARTICLES - 1]
            .windows(2)
            .map(|p| ((p[1].x - p[0].x).powi(2) + ((p[1].y - p[0].y) * 2.).powi(2)).sqrt())
            .sum::<f32>()
            / (PARTICLES - 3) as f32;
        Self {
            positions,
            previous: positions,
            a,
            b,
            rest,
            awake: 180,
        }
    }
    fn update(&mut self, a: Point, b: Point, dt: f32, reduced: bool) {
        if a != self.a || b != self.b {
            *self = Self::new(a, b);
        }
        if reduced {
            self.awake = 0;
            return;
        }
        if self.awake == 0 {
            return;
        }
        self.awake -= 1;
        let dt = dt.clamp(0.001, 0.025);
        for i in 2..PARTICLES - 2 {
            let p = self.positions[i];
            let previous = self.previous[i];
            self.previous[i] = p;
            self.positions[i] = Point::new(
                p.x + (p.x - previous.x) * 0.97,
                p.y + (p.y - previous.y) * 0.97 + 25. * dt * dt,
            );
        }
        for _ in 0..8 {
            self.positions[0] = a;
            self.positions[PARTICLES - 1] = b;
            self.positions[1] = Point::new(a.x, a.y + PLUG_LEAD);
            self.positions[PARTICLES - 2] = Point::new(b.x, b.y + PLUG_LEAD);
            for i in 1..PARTICLES - 2 {
                let (dx, dy) = (
                    self.positions[i + 1].x - self.positions[i].x,
                    (self.positions[i + 1].y - self.positions[i].y) * 2.,
                );
                let distance = (dx * dx + dy * dy).sqrt().max(0.001);
                let correction = (distance - self.rest) / distance * 0.5;
                if i != 1 {
                    self.positions[i].x += dx * correction;
                    self.positions[i].y += dy * correction * 0.5;
                }
                if i + 1 != PARTICLES - 2 {
                    self.positions[i + 1].x -= dx * correction;
                    self.positions[i + 1].y -= dy * correction * 0.5;
                }
            }
        }
        self.positions[0] = a;
        self.positions[PARTICLES - 1] = b;
    }
}

pub struct Ui {
    pub pointer: Point,
    hovered: Option<Hit>,
    hovered_cable: Option<u64>,
    selected_cable: Option<u64>,
    hover_since: Instant,
    capture: Option<Capture>,
    keyboard_edit: bool,
    keyboard_move: bool,
    pub placement: Option<ModuleKind>,
    ropes: HashMap<u64, Rope>,
    cables: CableLayer,
    monitor: crate::monitor::Display,
    scope_displays: HashMap<ModuleId, ScopeDisplay>,
    scope_topology: u64,
    last_frame: Instant,
    input: TextInput,
    list: SelectList<Line<'static>>,
    replace_value: bool,
    notice_since: Instant,
    last_notice: String,
}
impl Default for Ui {
    fn default() -> Self {
        Self {
            pointer: Point::new(40., 12.),
            hovered: None,
            hovered_cable: None,
            selected_cable: None,
            hover_since: Instant::now(),
            capture: None,
            keyboard_edit: false,
            keyboard_move: false,
            placement: None,
            ropes: HashMap::new(),
            cables: CableLayer::default(),
            monitor: crate::monitor::Display::default(),
            scope_displays: HashMap::new(),
            scope_topology: 0,
            last_frame: Instant::now(),
            input: TextInput::default(),
            list: SelectList::default(),
            replace_value: false,
            notice_since: Instant::now(),
            last_notice: String::new(),
        }
    }
}
impl Ui {
    pub fn needs_animation(&self, s: &AppState, live_audio: bool) -> bool {
        self.capture.is_some()
            || self.placement.is_some()
            || live_audio
            || (!s.reduced_motion && !s.hide_cables && self.ropes.values().any(|r| r.awake > 0))
            || ((self.hovered.is_some() || self.hovered_cable.is_some())
                && self.hover_since.elapsed() < Duration::from_millis(350))
            || (!s.notice.is_empty() && self.notice_since.elapsed() < Duration::from_millis(4100))
    }
    pub fn hit(&self, s: &AppState, area: Rect, x: u16, y: u16) -> Option<Hit> {
        if !area.contains((x, y).into()) {
            return None;
        }
        let p = s
            .camera
            .world(Point::new((x - area.x) as f32, (y - area.y) as f32));
        for m in s.patch.modules.iter().rev() {
            let o = m.origin();
            let (lx, ly) = (p.x - o.x, p.y - o.y);
            if lx < 0. || ly < 0. || lx >= m.kind.spec().width as f32 || ly >= RACK_HEIGHT as f32 {
                continue;
            }
            let base = Hit {
                module: m.id,
                control: None,
                title: ly < 3.,
                step: None,
            };
            if s.camera.scale() < 0.999 {
                return Some(base);
            }
            for (i, c) in m.kind.spec().controls.iter().enumerate() {
                let (w, h) = c.kind.size();
                if lx >= c.x as f32
                    && ly >= c.y as f32
                    && lx < (c.x + w) as f32
                    && ly < (c.y + h) as f32
                {
                    let step = if c.kind == ControlKind::Steps {
                        Some(
                            (((ly - c.y as f32) / 4.).floor() as u8 * 8
                                + ((lx - c.x as f32) / 4.).floor() as u8)
                                .min(15),
                        )
                    } else {
                        None
                    };
                    return Some(Hit {
                        control: Some(i),
                        step,
                        ..base
                    });
                }
            }
            return Some(base);
        }
        None
    }
    fn focused_param(s: &AppState) -> Option<(ModuleId, ParamId, f32)> {
        s.focused_parameter()
    }
    fn cable_at(&self, s: &AppState, p: Point) -> Option<u64> {
        if s.hide_cables {
            return None;
        }
        let mut closest = (0.8_f32, None);
        for (id, rope) in &self.ropes {
            for pair in rope.positions.windows(2) {
                let a = s.camera.screen(pair[0]);
                let b = s.camera.screen(pair[1]);
                let (dx, dy) = (b.x - a.x, (b.y - a.y) * 2.);
                let (px, py) = (p.x - a.x, (p.y - a.y) * 2.);
                let t = ((px * dx + py * dy) / (dx * dx + dy * dy).max(0.0001)).clamp(0., 1.);
                let distance = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
                if distance < closest.0 {
                    closest = (distance, Some(*id));
                }
            }
        }
        closest.1
    }
    fn parameter_actions(
        s: &AppState,
        id: ModuleId,
        param: ParamId,
        kind: ControlKind,
        event: &tui_dispatch::EventKind,
        area: Rect,
    ) -> Vec<Action> {
        let Some(module) = s.patch.module(id) else {
            return vec![];
        };
        let props = ParameterProps {
            spec: &module.kind.spec().parameters[param.0 as usize],
            value: module.values[param.0 as usize],
            interaction: ControlInteraction::new(true, false, true),
            view: View {
                camera: s.camera,
                clip: area,
            },
            origin: Point::default(),
            accent: color(module.kind.spec().accent),
        };
        let map = |e| Action::Module(id, ModuleEvent::Parameter(param, e));
        match kind {
            ControlKind::Slider(_) => Slider
                .handle_event(event, props)
                .into_iter()
                .map(map)
                .collect(),
            ControlKind::Switch(_) => Switch
                .handle_event(event, props)
                .into_iter()
                .map(map)
                .collect(),
            _ => Knob
                .handle_event(event, props)
                .into_iter()
                .map(map)
                .collect(),
        }
    }
    pub fn event(&mut self, event: &Event, area: Rect, s: &AppState) -> Vec<Action> {
        if let Event::Key(k) = event {
            if k.kind == KeyEventKind::Release {
                return vec![];
            }
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return vec![Action::Quit];
            }
        }
        if matches!(event, Event::FocusLost) {
            self.capture = None;
            self.keyboard_edit = false;
            self.keyboard_move = false;
            return if s.gesture.is_some() || s.pending_port.is_some() {
                vec![Action::Cancel]
            } else {
                vec![]
            };
        }
        if s.overlay != Overlay::None {
            return self.overlay_event(event, area, s);
        }
        if let Event::Key(key) = event {
            let shift = key.modifiers.contains(KeyModifiers::SHIFT);
            let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            if key.code == KeyCode::Esc {
                self.capture = None;
                self.keyboard_edit = false;
                self.keyboard_move = false;
                if self.placement.take().is_some() {
                    return vec![];
                }
                if self.selected_cable.take().is_some() {
                    return vec![];
                }
                return vec![Action::Cancel];
            }
            if self.capture.is_some() {
                return if key.code == KeyCode::Char('m') {
                    vec![Action::ToggleMute]
                } else {
                    vec![]
                };
            }
            if self.placement.is_some() {
                let delta = match key.code {
                    KeyCode::Char('h') | KeyCode::Left => (-2., 0.),
                    KeyCode::Char('l') | KeyCode::Right => (2., 0.),
                    KeyCode::Char('j') | KeyCode::Down => (0., ROW_PITCH as f32),
                    KeyCode::Char('k') | KeyCode::Up => (0., -ROW_PITCH as f32),
                    _ => (0., 0.),
                };
                if key.code == KeyCode::Enter {
                    return self.place(s);
                }
                self.pointer.x += delta.0 * s.camera.scale();
                self.pointer.y += delta.1 * s.camera.scale();
                return vec![];
            }
            if self.keyboard_move {
                if key.code == KeyCode::Enter {
                    self.keyboard_move = false;
                    return vec![Action::CommitGesture];
                }
                let delta = match key.code {
                    KeyCode::Char('h') | KeyCode::Left => (-2, 0),
                    KeyCode::Char('l') | KeyCode::Right => (2, 0),
                    KeyCode::Char('j') | KeyCode::Down => (0, 1),
                    KeyCode::Char('k') | KeyCode::Up => (0, -1),
                    _ => (0, 0),
                };
                return s
                    .selected_module()
                    .map(|m| vec![Action::Move(m.id, m.x + delta.0, m.row + delta.1)])
                    .unwrap_or_default();
            }
            if self.keyboard_edit {
                if key.code == KeyCode::Enter {
                    self.keyboard_edit = false;
                    return vec![Action::CommitGesture];
                }
                return if let Some((id, p, _)) = Self::focused_param(s) {
                    let kind =
                        s.selected_module().unwrap().kind.spec().controls[s.focused.unwrap()].kind;
                    Self::parameter_actions(
                        s,
                        id,
                        p,
                        kind,
                        &tui_dispatch::EventKind::Key(*key),
                        area,
                    )
                } else {
                    vec![]
                };
            }
            let action = match key.code {
                KeyCode::Tab => Some(Action::CycleModule(1)),
                KeyCode::BackTab => Some(Action::CycleModule(-1)),
                KeyCode::Char('h') | KeyCode::Left => Some(Action::Navigate(-1, 0)),
                KeyCode::Char('l') | KeyCode::Right => Some(Action::Navigate(1, 0)),
                KeyCode::Char('j') | KeyCode::Down => Some(Action::Navigate(0, 1)),
                KeyCode::Char('k') | KeyCode::Up => Some(Action::Navigate(0, -1)),
                KeyCode::Char('H') => Some(Action::Pan(-8., 0.)),
                KeyCode::Char('L') => Some(Action::Pan(8., 0.)),
                KeyCode::Char('J') => Some(Action::Pan(0., 5.)),
                KeyCode::Char('K') => Some(Action::Pan(0., -5.)),
                KeyCode::Char('+') | KeyCode::Char('=') => {
                    Some(Action::Zoom(-1, Self::keyboard_zoom_anchor(s, area)))
                }
                KeyCode::Char('-') => Some(Action::Zoom(1, Self::keyboard_zoom_anchor(s, area))),
                KeyCode::Char('0') => Some(Action::Fit(area.width, area.height)),
                KeyCode::Char('f') => Some(Action::Frame(area.width, area.height)),
                KeyCode::Char('a') => Some(Action::Picker),
                KeyCode::Char('?') => Some(Action::Help),
                KeyCode::Char('u') => Some(Action::Undo),
                KeyCode::Char('r') if ctrl => Some(Action::Redo),
                KeyCode::Char('s') if ctrl => Some(Action::Save),
                KeyCode::Char('o') if ctrl => Some(Action::Open),
                KeyCode::Char('d') => Some(Action::Duplicate),
                KeyCode::Delete | KeyCode::Char('x') => {
                    if let Some(id) = self.selected_cable.take() {
                        return vec![Action::DeleteCable(id)];
                    }
                    if let Some(m) = s.selected_module() {
                        if let Some(ControlPlacement {
                            kind: ControlKind::Port(p),
                            ..
                        }) = s.focused.and_then(|i| m.kind.spec().controls.get(i))
                        {
                            Some(Action::Disconnect(Endpoint {
                                module: m.id,
                                port: *p,
                            }))
                        } else {
                            Some(Action::Delete)
                        }
                    } else {
                        None
                    }
                }
                KeyCode::Char('g') if s.selected.is_some() => {
                    self.keyboard_move = true;
                    Some(Action::BeginGesture)
                }
                KeyCode::Char(' ') => Some(Action::TogglePlay),
                KeyCode::Char('m') => Some(Action::ToggleMute),
                KeyCode::Char('c') => Some(Action::ToggleCables),
                KeyCode::Char('e') => {
                    self.replace_value = true;
                    Some(Action::ValueEditor)
                }
                KeyCode::Char('r') => Self::focused_param(s).map(|(id, p, _)| {
                    Action::Module(
                        id,
                        ModuleEvent::Parameter(
                            p,
                            ControlEvent::SetNormalized(
                                s.patch.module(id).unwrap().kind.spec().parameters[p.0 as usize]
                                    .default,
                            ),
                        ),
                    )
                }),
                KeyCode::Char('[') | KeyCode::Char(']')
                    if s.selected_module()
                        .is_some_and(|m| m.kind == ModuleKind::Sequencer) =>
                {
                    Some(Action::StepFocus(if key.code == KeyCode::Char('[') {
                        s.step_cursor.wrapping_sub(1) % 16
                    } else {
                        (s.step_cursor + 1) % 16
                    }))
                }
                KeyCode::Enter => {
                    if let Some(m) = s.selected_module() {
                        if let Some(i) = s.focused {
                            match m.kind.spec().controls[i].kind {
                                ControlKind::Port(p) => Some(Action::Patch(Endpoint {
                                    module: m.id,
                                    port: p,
                                })),
                                ControlKind::Button(button) => Some(self.button_action(m, button)),
                                ControlKind::Steps if shift => Some(Action::Module(
                                    m.id,
                                    ModuleEvent::ToggleStep(s.step_cursor),
                                )),
                                _ => {
                                    self.keyboard_edit = true;
                                    Some(Action::BeginGesture)
                                }
                            }
                        } else {
                            Some(Action::FocusControl(Some(0)))
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };
            return action.into_iter().collect();
        }
        if let Event::Mouse(mouse) = event {
            self.pointer = Point::new(
                mouse.column.saturating_sub(area.x) as f32,
                mouse.row.saturating_sub(area.y) as f32,
            );
            let hit = self.hit(s, area, mouse.column, mouse.row);
            let cable = if hit.is_none_or(|h| h.control.is_none() && !h.title) {
                self.cable_at(s, self.pointer)
            } else {
                None
            };
            if hit != self.hovered || cable != self.hovered_cable {
                self.hovered = hit;
                self.hovered_cable = cable;
                self.hover_since = Instant::now();
            }
            let world = s.camera.world(self.pointer);
            if let Some(capture) = self.capture {
                if matches!(mouse.kind, MouseEventKind::Up(_)) {
                    self.capture = None;
                    if matches!(capture, Capture::Cable) {
                        if let Some(h) = hit {
                            if let Some(i) = h.control {
                                if let ControlKind::Port(p) =
                                    s.patch.module(h.module).unwrap().kind.spec().controls[i].kind
                                {
                                    return vec![Action::Patch(Endpoint {
                                        module: h.module,
                                        port: p,
                                    })];
                                }
                            }
                        }
                        return vec![Action::EndPatch];
                    }
                    return vec![Action::CommitGesture];
                }
                if matches!(mouse.kind, MouseEventKind::Drag(_) | MouseEventKind::Moved) {
                    let mut actions = vec![];
                    match capture {
                        Capture::Parameter {
                            module,
                            param,
                            start,
                            value,
                        } => actions.push(Action::Module(
                            module,
                            ModuleEvent::Parameter(
                                param,
                                ControlEvent::SetNormalized(
                                    value
                                        + (start.y - self.pointer.y)
                                            * if mouse.modifiers.contains(KeyModifiers::SHIFT) {
                                                0.001
                                            } else {
                                                0.0125
                                            },
                                ),
                            ),
                        )),
                        Capture::Move {
                            module,
                            start,
                            x,
                            row,
                        } => {
                            actions.push(Action::Move(
                                module,
                                (x as f32 + (world.x - start.x)).round() as i32 / 2 * 2,
                                row + ((world.y - start.y) / ROW_PITCH as f32).round() as i32,
                            ));
                            if self.pointer.x < 3. {
                                actions.push(Action::Pan(-1., 0.));
                            } else if self.pointer.x > area.width as f32 - 3. {
                                actions.push(Action::Pan(1., 0.));
                            }
                            if self.pointer.y < 2. {
                                actions.push(Action::Pan(0., -0.5));
                            } else if self.pointer.y > area.height as f32 - 2. {
                                actions.push(Action::Pan(0., 0.5));
                            }
                        }
                        Capture::Pan { start, x, y } => {
                            actions.push(Action::Pan(
                                x - (self.pointer.x - start.x) / s.camera.scale() - s.camera.x,
                                y - (self.pointer.y - start.y) / s.camera.scale() - s.camera.y,
                            ));
                        }
                        Capture::Cable => {}
                    }
                    return actions;
                }
                return vec![];
            }
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Middle)
                | MouseEventKind::Down(MouseButton::Right) => {
                    self.capture = Some(Capture::Pan {
                        start: self.pointer,
                        x: s.camera.x,
                        y: s.camera.y,
                    });
                    return vec![];
                }
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                    let direction = if mouse.kind == MouseEventKind::ScrollUp {
                        -1.
                    } else {
                        1.
                    };
                    if mouse.modifiers.contains(KeyModifiers::CONTROL) {
                        return vec![Action::Zoom(direction as i8, self.pointer)];
                    }
                    if let Some(h) = hit {
                        if let Some(i) = h.control {
                            let m = s.patch.module(h.module).unwrap();
                            let c = &m.kind.spec().controls[i];
                            let param = c.kind.param().or(h.step.map(|step| ParamId(step + 2)));
                            if let Some(p) = param {
                                let mut actions =
                                    vec![Action::Select(Some(m.id)), Action::FocusControl(Some(i))];
                                if let Some(step) = h.step {
                                    actions.push(Action::StepFocus(step));
                                }
                                actions.extend(Self::parameter_actions(
                                    s,
                                    m.id,
                                    p,
                                    c.kind,
                                    &tui_dispatch::EventKind::Mouse(*mouse),
                                    area,
                                ));
                                return actions;
                            }
                        }
                    }
                    return vec![if mouse.modifiers.contains(KeyModifiers::SHIFT) {
                        Action::Pan(direction * 5., 0.)
                    } else {
                        Action::Pan(0., direction * 3.)
                    }];
                }
                MouseEventKind::ScrollLeft => return vec![Action::Pan(-5., 0.)],
                MouseEventKind::ScrollRight => return vec![Action::Pan(5., 0.)],
                MouseEventKind::Down(MouseButton::Left) => {
                    if self.placement.is_some() {
                        return self.place(s);
                    }
                    if let Some(id) = self.hovered_cable {
                        self.selected_cable = Some(id);
                        return vec![Action::Select(None)];
                    }
                    self.selected_cable = None;
                    let Some(h) = hit else {
                        self.capture = Some(Capture::Pan {
                            start: self.pointer,
                            x: s.camera.x,
                            y: s.camera.y,
                        });
                        return vec![Action::Select(None)];
                    };
                    let m = s.patch.module(h.module).unwrap();
                    let mut actions =
                        vec![Action::Select(Some(m.id)), Action::FocusControl(h.control)];
                    if s.camera.scale() < 0.999 {
                        return vec![
                            Action::Select(Some(m.id)),
                            Action::Frame(area.width, area.height),
                        ];
                    }
                    if let Some(i) = h.control {
                        let c = &m.kind.spec().controls[i];
                        match c.kind {
                            ControlKind::Knob(p) | ControlKind::Slider(p) => {
                                self.capture = Some(Capture::Parameter {
                                    module: m.id,
                                    param: p,
                                    start: self.pointer,
                                    value: m.values[p.0 as usize],
                                });
                                actions.push(Action::BeginGesture);
                            }
                            ControlKind::Switch(p) => {
                                let value = (m.values[p.0 as usize] * 3.).round();
                                actions.push(Action::Module(
                                    m.id,
                                    ModuleEvent::Parameter(
                                        p,
                                        ControlEvent::SetNormalized(((value + 1.) % 4.) / 3.),
                                    ),
                                ));
                            }
                            ControlKind::Port(p) => {
                                let e = Endpoint {
                                    module: m.id,
                                    port: p,
                                };
                                if s.pending_port.is_some() {
                                    actions.push(Action::Patch(e));
                                } else {
                                    actions.push(Action::BeginGesture);
                                    self.capture = Some(Capture::Cable);
                                    if let Some(cable) = s.patch.cables.iter().find(|c| c.to == e) {
                                        actions.push(Action::DeleteCable(cable.id));
                                        actions.push(Action::Patch(cable.from));
                                    } else {
                                        actions.push(Action::Patch(e));
                                    }
                                }
                            }
                            ControlKind::Button(button) => {
                                actions.push(self.button_action(m, button))
                            }
                            ControlKind::Steps => {
                                let step = h.step.unwrap_or(0);
                                actions.push(Action::StepFocus(step));
                                if mouse.modifiers.contains(KeyModifiers::SHIFT) {
                                    actions
                                        .push(Action::Module(m.id, ModuleEvent::ToggleStep(step)));
                                } else {
                                    self.capture = Some(Capture::Parameter {
                                        module: m.id,
                                        param: ParamId(step + 2),
                                        start: self.pointer,
                                        value: m.values[step as usize + 2],
                                    });
                                    actions.push(Action::BeginGesture);
                                }
                            }
                            _ => {}
                        }
                    } else if h.title {
                        self.capture = Some(Capture::Move {
                            module: m.id,
                            start: world,
                            x: m.x,
                            row: m.row,
                        });
                        actions.push(Action::BeginGesture);
                    }
                    return actions;
                }
                _ => {}
            }
        }
        vec![]
    }
    fn place(&mut self, s: &AppState) -> Vec<Action> {
        let Some(kind) = self.placement else {
            return vec![];
        };
        let p = s.camera.world(self.pointer);
        let (x, row) = (
            (p.x / 2.).round() as i32 * 2,
            (p.y / ROW_PITCH as f32).floor() as i32,
        );
        if crate::reducer::fits(&s.patch, None, kind, x, row) {
            self.placement = None;
        }
        vec![Action::Add(kind, x, row)]
    }
    fn keyboard_zoom_anchor(s: &AppState, area: Rect) -> Point {
        s.selected_module()
            .map(|m| {
                let o = m.origin();
                s.camera.screen(Point::new(
                    o.x + m.kind.spec().width as f32 / 2.,
                    o.y + RACK_HEIGHT as f32 / 2.,
                ))
            })
            .unwrap_or(Point::new(area.width as f32 / 2., area.height as f32 / 2.))
    }
    fn menu_action(&mut self, index: usize, area: Rect) -> Vec<Action> {
        let action = match index {
            0 => Action::Picker,
            1 => Action::Save,
            2 => Action::Open,
            3 => Action::Fit(area.width, area.height),
            4 => Action::Frame(area.width, area.height),
            5 => Action::TogglePlay,
            6 => Action::ToggleMute,
            7 => Action::ToggleCables,
            8 => Action::ToggleMotion,
            9 => Action::Demo,
            10 => Action::Help,
            _ => Action::Quit,
        };
        vec![Action::CloseOverlay, action]
    }
    fn button_action(&mut self, module: &Module, button: ButtonKind) -> Action {
        match button {
            ButtonKind::Run => Action::TogglePlay,
            ButtonKind::Mute => Action::ToggleMute,
            ButtonKind::LoadMidi => {
                self.input = TextInput::default();
                Action::MidiFileDialog
            }
            ButtonKind::MidiPart => Action::MidiPartDialog,
            ButtonKind::MidiDevice => Action::DiscoverMidi,
            ButtonKind::Toggle(id) => Action::Module(
                module.id,
                ModuleEvent::Parameter(
                    id,
                    ControlEvent::SetNormalized(if module.values[id.0 as usize] < 0.5 {
                        1.
                    } else {
                        0.
                    }),
                ),
            ),
        }
    }
    fn overlay_choice(&mut self, s: &AppState, index: usize, area: Rect) -> Vec<Action> {
        let source = match s.overlay {
            Overlay::Menu => return self.menu_action(index, area),
            Overlay::Picker => {
                if let Some(kind) = s.available().get(index) {
                    self.placement = Some(*kind);
                    return vec![Action::CloseOverlay];
                }
                return vec![];
            }
            Overlay::MidiPart => {
                let Some(MidiSource::File(clip)) =
                    s.selected_module().and_then(|m| m.midi.as_ref())
                else {
                    return vec![];
                };
                let mut clip = clip.clone();
                clip.part = index;
                Some(MidiSource::File(clip))
            }
            Overlay::MidiDevice => index
                .checked_sub(1)
                .and_then(|i| s.midi_devices.get(i))
                .cloned()
                .map(MidiSource::Device),
            _ => return vec![],
        };
        s.selected
            .map(|id| vec![Action::Module(id, ModuleEvent::MidiSource(source))])
            .unwrap_or_default()
    }
    fn overlay_event(&mut self, event: &Event, area: Rect, s: &AppState) -> Vec<Action> {
        let panel = modal_rect(area, s.overlay);
        let count = overlay_count(s);
        if let Event::Paste(text) = event {
            if matches!(
                s.overlay,
                Overlay::Value | Overlay::MidiFile | Overlay::Picker
            ) {
                let text: String = text.chars().filter(|ch| !ch.is_control()).collect();
                let end = tui_dispatch::process_raw_event(tui_dispatch::RawEvent::Key(
                    crossterm::event::KeyEvent::new(KeyCode::End, KeyModifiers::NONE),
                ));
                let _ = self.input.handle_event(&end, input_props(&text, s.overlay));
                self.replace_value = false;
                return vec![if s.overlay == Overlay::Picker {
                    Action::Query(text)
                } else {
                    Action::ValueText(text)
                }];
            }
        }
        let raw = match event {
            Event::Key(k) => Some(tui_dispatch::process_raw_event(
                tui_dispatch::RawEvent::Key(*k),
            )),
            _ => None,
        };
        if let Event::Key(k) = event {
            if k.code == KeyCode::Esc {
                return vec![Action::CloseOverlay];
            }
            if s.overlay == Overlay::Help {
                return if matches!(k.code, KeyCode::Char('?') | KeyCode::Enter) {
                    vec![Action::CloseOverlay]
                } else {
                    vec![]
                };
            }
            if matches!(s.overlay, Overlay::Value | Overlay::MidiFile) {
                if k.code == KeyCode::Enter {
                    return if s.overlay == Overlay::Value {
                        vec![Action::ApplyValue]
                    } else if let Some(id) = s.selected {
                        vec![Action::ImportMidi(id, s.value_text.clone())]
                    } else {
                        vec![]
                    };
                }
                let replace = s.overlay == Overlay::Value
                    && self.replace_value
                    && matches!(k.code, KeyCode::Char(_));
                if replace {
                    self.input = TextInput::default();
                }
                if let Some(raw) = raw {
                    let result = self
                        .input
                        .handle_event(
                            &raw,
                            input_props(if replace { "" } else { &s.value_text }, s.overlay),
                        )
                        .into_iter()
                        .collect();
                    self.replace_value = false;
                    return result;
                }
            }
            let next = match k.code {
                KeyCode::Down => Some((s.overlay_index + 1) % count.max(1)),
                KeyCode::Up => Some((s.overlay_index + count.max(1) - 1) % count.max(1)),
                KeyCode::Char('j') if s.overlay == Overlay::Menu => {
                    Some((s.overlay_index + 1) % count)
                }
                KeyCode::Char('k') if s.overlay == Overlay::Menu => {
                    Some((s.overlay_index + count - 1) % count)
                }
                _ => None,
            };
            if let Some(i) = next {
                return vec![Action::OverlayIndex(i)];
            }
            if k.code == KeyCode::Enter && s.overlay_index < count {
                return self.overlay_choice(s, s.overlay_index, area);
            }
            if s.overlay == Overlay::Picker {
                if let Some(raw) = raw {
                    return self
                        .input
                        .handle_event(&raw, input_props(&s.query, Overlay::Picker))
                        .into_iter()
                        .collect();
                }
            }
        }
        if let Event::Mouse(m) = event {
            let inside = panel.contains((m.column, m.row).into());
            match m.kind {
                MouseEventKind::Down(MouseButton::Left) if !inside => {
                    return vec![Action::CloseOverlay];
                }
                MouseEventKind::Down(MouseButton::Left) if m.row >= panel.y + 4 => {
                    let row = usize::from(m.row - panel.y - 4);
                    if let Some(index) = list_window(panel, count, s.overlay_index).nth(row) {
                        return self.overlay_choice(s, index, area);
                    }
                }
                MouseEventKind::ScrollUp if inside && count > 0 => {
                    return vec![Action::OverlayIndex(s.overlay_index.saturating_sub(1))];
                }
                MouseEventKind::ScrollDown if inside && count > 0 => {
                    return vec![Action::OverlayIndex((s.overlay_index + 1).min(count - 1))];
                }
                _ => {}
            }
        }
        vec![]
    }
    pub fn render(&mut self, f: &mut Frame, area: Rect, s: &AppState, shared: &Shared) {
        self.render_with_scopes(f, area, s, shared, None)
    }

    pub fn render_with_scopes(
        &mut self,
        f: &mut Frame,
        area: Rect,
        s: &AppState,
        shared: &Shared,
        scopes: Option<&crate::audio::ScopeFeeds>,
    ) {
        fill_screen(f, area, BACKGROUND);
        let view = View {
            camera: s.camera,
            clip: area,
        };
        // Rails extend across the viewport, regardless of occupied module bounds.
        for y in 0..area.height {
            let wy = s.camera.world(Point::new(0., y as f32)).y;
            if (wy / ROW_PITCH as f32).fract().abs() < 0.025 {
                for x in (0..area.width).step_by(6) {
                    screen_put(
                        f,
                        area,
                        (area.x + x) as i32,
                        (area.y + y) as i32,
                        '·',
                        Color::Rgb(37, 41, 45),
                    );
                }
            }
        }
        self.monitor.update(&shared.monitor);
        if self.scope_topology != s.topology {
            self.scope_displays.clear();
            self.scope_topology = s.topology;
        }
        let peak = shared.peak();
        let step = shared.step.load(std::sync::atomic::Ordering::Relaxed);
        let transport_us = shared
            .transport_us
            .load(std::sync::atomic::Ordering::Relaxed);
        let mut foreground_knobs = Vec::new();
        for m in &s.patch.modules {
            let p = view.camera.screen(m.origin());
            let scale = s.camera.scale();
            if p.x + m.kind.spec().width as f32 * scale < 0.
                || p.y + RACK_HEIGHT as f32 * scale < 0.
                || p.x >= area.width as f32
                || p.y >= area.height as f32
            {
                continue;
            }
            let editing = match self.capture {
                Some(Capture::Parameter { module, .. }) if module == m.id => s.focused,
                _ => {
                    if self.keyboard_edit && s.selected == Some(m.id) {
                        s.focused
                    } else {
                        None
                    }
                }
            };
            let scope = scopes
                .and_then(|feeds| feeds.input(s.topology, m.id))
                .filter(|_| scale >= 0.999)
                .map(|feed| {
                    let spec = m.kind.spec();
                    let setting = |i: usize| spec.parameters[i].scale.physical(m.values[i]);
                    let sweep = match setting(3) as usize {
                        0 => Sweep::Rising,
                        1 => Sweep::Falling,
                        _ => Sweep::Free,
                    };
                    let display = self.scope_displays.entry(m.id).or_default();
                    display.update(feed, setting(0), setting(2), sweep);
                    &*display
                });
            module_panel(
                f,
                area,
                PanelProps {
                    module: m,
                    patch: &s.patch,
                    view,
                    selected: s.selected == Some(m.id),
                    focused: if s.selected == Some(m.id) {
                        s.focused
                    } else {
                        None
                    },
                    hovered: self
                        .hovered
                        .filter(|h| h.module == m.id)
                        .and_then(|h| h.control),
                    editing,
                    peak,
                    muted: s.muted,
                    playing: s.playing,
                    step,
                    step_cursor: s.step_cursor,
                    transport_us,
                    monitor: &self.monitor,
                    scope,
                    foreground_knobs: &mut foreground_knobs,
                },
            );
        }
        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        self.ropes
            .retain(|id, _| s.patch.cables.iter().any(|c| c.id == *id));
        self.cables.clear(area);
        let active_port = self.hovered.and_then(|h| {
            h.control.and_then(|i| {
                s.patch.module(h.module).and_then(|m| {
                    if let ControlKind::Port(p) = m.kind.spec().controls[i].kind {
                        Some(Endpoint {
                            module: m.id,
                            port: p,
                        })
                    } else {
                        None
                    }
                })
            })
        });
        if !s.hide_cables {
            for cable in &s.patch.cables {
                let (Some(a), Some(b)) = (s.patch.position(cable.from), s.patch.position(cable.to))
                else {
                    continue;
                };
                let rope = self
                    .ropes
                    .entry(cable.id)
                    .or_insert_with(|| Rope::new(a, b));
                rope.update(a, b, dt, s.reduced_motion);
                let wire = self.selected_cable.or(self.hovered_cable);
                let highlighted = if let Some(id) = wire {
                    cable.id == id
                } else {
                    active_port.is_none_or(|p| cable.from == p || cable.to == p)
                };
                let ink = dim(
                    CABLE_COLORS[cable.color as usize % 5],
                    if !highlighted {
                        0.22
                    } else if wire.is_some() || active_port.is_some() {
                        1.0
                    } else {
                        0.88
                    },
                );
                for segment in rope.positions.windows(2) {
                    let a = s.camera.screen(segment[0]);
                    let b = s.camera.screen(segment[1]);
                    self.cables.stroke(a, b, ink, cable.id);
                }
            }
        }
        if let Some(e) = s.pending_port {
            if let Some(a) = s.patch.position(e) {
                let a = s.camera.screen(a);
                let mut previous = a;
                for i in 0..=120 {
                    let t = i as f32 / 120.;
                    let point = Point::new(
                        a.x + (self.pointer.x - a.x) * t,
                        a.y + (self.pointer.y - a.y) * t + 4. * t * (1. - t) * 3.,
                    );
                    self.cables.stroke(previous, point, TEXT, u64::MAX);
                    previous = point;
                }
            }
        }
        self.cables.render(f, area);
        for props in foreground_knobs {
            Knob.render(f, area, props);
        }
        if let Some(kind) = self.placement {
            let p = s.camera.world(self.pointer);
            let x = (p.x / 2.).round() as i32 * 2;
            let row = (p.y / ROW_PITCH as f32).floor() as i32;
            let valid = crate::reducer::fits(&s.patch, None, kind, x, row);
            view.fill(
                f,
                Point::new(x as f32, (row * ROW_PITCH) as f32),
                kind.spec().width as i32,
                RACK_HEIGHT,
                if valid {
                    Color::Rgb(42, 58, 51)
                } else {
                    Color::Rgb(65, 39, 40)
                },
            );
            let (sx, sy) = view.screen(Point::new(x as f32, (row * ROW_PITCH) as f32));
            screen_text(
                f,
                area,
                sx + 2,
                sy + 1,
                kind.spec().name,
                if valid {
                    CABLE_COLORS[1]
                } else {
                    CABLE_COLORS[0]
                },
            );
        }
        if s.overlay == Overlay::None {
            self.popover(f, area, s);
        }
        if self.last_notice != s.notice {
            self.last_notice = s.notice.clone();
            self.notice_since = Instant::now();
        }
        if !s.notice.is_empty() && self.notice_since.elapsed() < Duration::from_secs(4) {
            let width = (s.notice.chars().count() as u16 + 4).min(area.width);
            let r = Rect::new(
                area.x + (area.width - width) / 2,
                area.y + area.height.saturating_sub(3),
                width,
                2.min(area.height),
            );
            fill_screen(f, r, SURFACE);
            screen_text(f, r, r.x as i32 + 2, r.y as i32, &s.notice, TEXT);
        }
        if s.muted {
            screen_text(
                f,
                area,
                area.right().saturating_sub(7) as i32,
                area.y as i32 + 1,
                "MUTED",
                CABLE_COLORS[0],
            );
        }
        if s.overlay != Overlay::None {
            self.render_overlay(f, area, s);
        }
    }
    fn popover(&self, f: &mut Frame, area: Rect, s: &AppState) {
        if let Some(id) = self.selected_cable.or(self
            .hovered_cable
            .filter(|_| self.hover_since.elapsed() > Duration::from_millis(280)))
        {
            if let Some(c) = s.patch.cables.iter().find(|c| c.id == id) {
                let source = s.patch.module(c.from.module).unwrap();
                let target = s.patch.module(c.to.module).unwrap();
                let a = format!(
                    "{} #{} / {}",
                    source.kind.spec().name,
                    source.id.0,
                    s.patch.port(c.from).unwrap().name
                );
                let b = format!(
                    "{} #{} / {}",
                    target.kind.spec().name,
                    target.id.0,
                    s.patch.port(c.to).unwrap().name
                );
                let width = (a.chars().count().max(b.chars().count()) as u16 + 4).min(area.width);
                let r = Rect::new(
                    area.x + (self.pointer.x as u16 + 2).min(area.width.saturating_sub(width)),
                    area.y + (self.pointer.y as u16 + 1).min(area.height.saturating_sub(4)),
                    width,
                    4.min(area.height),
                );
                fill_screen(f, r, SURFACE);
                screen_text(
                    f,
                    r,
                    r.x as i32 + 2,
                    r.y as i32,
                    &a,
                    CABLE_COLORS[c.color as usize % 5],
                );
                screen_text(f, r, r.x as i32 + 2, r.y as i32 + 1, "↓", MUTED);
                screen_text(f, r, r.x as i32 + 2, r.y as i32 + 2, &b, TEXT);
                return;
            }
        }
        let focused = s.selected.zip(s.focused).map(|(module, i)| Hit {
            module,
            control: Some(i),
            title: false,
            step: None,
        });
        let hit = if self.capture.is_some() || self.keyboard_edit {
            focused
        } else {
            self.hovered
                .filter(|_| self.hover_since.elapsed() > Duration::from_millis(280))
                .or(focused)
        };
        let Some(h) = hit else {
            return;
        };
        let Some(m) = s.patch.module(h.module) else {
            return;
        };
        if let Some(i) = h.control {
            let c = &m.kind.spec().controls[i];
            let param = c.kind.param().or(if c.kind == ControlKind::Steps {
                Some(ParamId(h.step.unwrap_or(s.step_cursor) + 2))
            } else {
                None
            });
            let Some(p) = param else {
                if let ControlKind::Port(port) = c.kind {
                    let endpoint = Endpoint { module: m.id, port };
                    let spec = &m.kind.spec().ports[port.0 as usize];
                    let count = s
                        .patch
                        .cables
                        .iter()
                        .filter(|c| c.from == endpoint || c.to == endpoint)
                        .count();
                    let width = 32.min(area.width);
                    let r = Rect::new(
                        area.x + (self.pointer.x as u16 + 2).min(area.width.saturating_sub(width)),
                        area.y + (self.pointer.y as u16 + 2).min(area.height.saturating_sub(4)),
                        width,
                        4.min(area.height),
                    );
                    fill_screen(f, r, SURFACE);
                    screen_text(
                        f,
                        r,
                        r.x as i32 + 2,
                        r.y as i32,
                        &format!("{} / {}", m.kind.spec().name, spec.name),
                        color(m.kind.spec().accent),
                    );
                    screen_text(
                        f,
                        r,
                        r.x as i32 + 2,
                        r.y as i32 + 2,
                        &format!("{:?} · {:?} · {count} cables", spec.signal, spec.direction),
                        TEXT,
                    );
                }
                return;
            };
            let spec = &m.kind.spec().parameters[p.0 as usize];
            let origin = m.origin();
            let pos = s
                .camera
                .screen(Point::new(origin.x + c.x as f32, origin.y + c.y as f32));
            let width = 30.min(area.width);
            let height = 4.min(area.height);
            let right = pos.x as i32 + 11;
            let x = if right + width as i32 <= area.width as i32 {
                right
            } else {
                pos.x as i32 - width as i32 - 1
            }
            .clamp(0, area.width.saturating_sub(width) as i32);
            let y = (pos.y as i32).clamp(0, area.height.saturating_sub(height) as i32);
            let r = Rect::new(area.x + x as u16, area.y + y as u16, width, height);
            fill_screen(f, r, SURFACE);
            screen_text(
                f,
                r,
                r.x as i32 + 2,
                r.y as i32,
                &format!("{} · {}", m.kind.spec().name, spec.name),
                MUTED,
            );
            screen_text(
                f,
                r,
                r.x as i32 + 2,
                r.y as i32 + 2,
                &spec.label(m.values[p.0 as usize]),
                color(m.kind.spec().accent),
            );
        }
    }
    fn render_overlay(&mut self, f: &mut Frame, area: Rect, s: &AppState) {
        let panel = modal_rect(area, s.overlay);
        let mut content = |f: &mut Frame, r: Rect| {
            let x = r.x as i32 + 2;
            let y = r.y as i32 + 1;
            let title = match s.overlay {
                Overlay::Menu => "MODULAR / RACK",
                Overlay::Picker => "ADD MODULE",
                Overlay::Value => "PARAMETER VALUE",
                Overlay::MidiFile => "LOAD MIDI FILE",
                Overlay::MidiPart => "SELECT MIDI PART",
                Overlay::MidiDevice => "SELECT MIDI DEVICE",
                _ => "CONTROLS",
            };
            screen_text(f, r, x, y, title, CABLE_COLORS[1]);
            match s.overlay {
                Overlay::Menu | Overlay::Picker | Overlay::MidiPart | Overlay::MidiDevice => {
                    let items: Vec<Line<'static>> = match s.overlay {
                        Overlay::Menu => MENU.iter().map(|s| Line::from(*s)).collect(),
                        Overlay::Picker => s
                            .available()
                            .iter()
                            .map(|kind| {
                                Line::from(format!(
                                    "{:<17} {}",
                                    kind.spec().name,
                                    kind.spec().subtitle
                                ))
                            })
                            .collect(),
                        Overlay::MidiPart => {
                            match s.selected_module().and_then(|module| module.midi.as_ref()) {
                                Some(MidiSource::File(clip)) => clip
                                    .song
                                    .parts
                                    .iter()
                                    .map(|part| Line::from(part.label()))
                                    .collect(),
                                _ => vec![],
                            }
                        }
                        Overlay::MidiDevice => std::iter::once(Line::from("Disconnect"))
                            .chain(s.midi_devices.iter().map(|device| {
                                if s.midi_devices
                                    .iter()
                                    .any(|other| other.name == device.name && other.id != device.id)
                                {
                                    Line::from(format!("{} ({})", device.name, device.id))
                                } else {
                                    Line::from(device.name.clone())
                                }
                            }))
                            .collect(),
                        _ => unreachable!(),
                    };
                    if s.overlay == Overlay::Picker {
                        self.input.render(
                            f,
                            Rect::new(r.x + 2, r.y + 2, r.width.saturating_sub(4), 1),
                            input_props(&s.query, Overlay::Picker),
                        );
                    }
                    if s.overlay == Overlay::MidiDevice && s.midi_devices.is_empty() {
                        screen_text(f, r, x, y + 1, "No MIDI inputs detected", MUTED);
                    }
                    let visible = list_window(r, items.len(), s.overlay_index);
                    let first = visible.start;
                    let items = &items[visible];
                    self.list.render(
                        f,
                        Rect::new(
                            r.x + 2,
                            r.y + 4,
                            r.width.saturating_sub(4),
                            r.height.saturating_sub(5),
                        ),
                        SelectListProps {
                            count: items.len(),
                            items,
                            selected: s.overlay_index.saturating_sub(first),
                            is_focused: true,
                            style: SelectListStyle::minimal(),
                            behavior: SelectListBehavior {
                                show_scrollbar: false,
                                wrap_navigation: true,
                            },
                            on_select: Rc::new(move |i| Action::OverlayIndex(first + i)),
                            render_item: &|line| line.clone(),
                        },
                    );
                }
                Overlay::Value => {
                    if let Some((id, p, _)) = Self::focused_param(s) {
                        let spec =
                            &s.patch.module(id).unwrap().kind.spec().parameters[p.0 as usize];
                        screen_text(
                            f,
                            r,
                            x,
                            y + 2,
                            &format!("{} ({})", spec.name, spec.unit),
                            MUTED,
                        );
                    }
                    self.input.render(
                        f,
                        Rect::new(r.x + 2, r.y + 4, r.width.saturating_sub(4), 1),
                        input_props(&s.value_text, Overlay::Value),
                    );
                    screen_text(f, r, x, y + 6, "enter apply    esc cancel", MUTED);
                }
                Overlay::MidiFile => {
                    self.input.render(
                        f,
                        Rect::new(r.x + 2, r.y + 3, r.width.saturating_sub(4), 1),
                        input_props(&s.value_text, Overlay::MidiFile),
                    );
                    screen_text(f, r, x, y + 4, "enter load    esc cancel", MUTED);
                    if !s.notice.is_empty() {
                        screen_text(f, r, x, y + 6, &s.notice, CABLE_COLORS[0]);
                    }
                }
                Overlay::Help => {
                    let rows = [
                        "hjkl / tab    navigate / cycle modules",
                        "enter / esc   enter / back / menu",
                        "enter, h/l    edit a parameter",
                        "e / r         numeric value / reset",
                        "g, hjkl       move selected module",
                        "a / d / x     add / duplicate / delete",
                        "u / ctrl-r    undo / redo",
                        "HJKL          pan into empty rack space",
                        "+ / -         zoom in / out",
                        "0 / f         fit patch / frame selected",
                        "space / m     transport / master mute",
                        "c             hide / show cables",
                        "ctrl-s/ctrl-o save / load patch",
                        "[ / ]         sequencer step cursor",
                        "shift-enter   toggle selected step gate",
                        "drag knob     adjust; shift for precision",
                        "drag jack     connect / repatch cable",
                        "wheel         parameter, or pan rack",
                        "ctrl-wheel    zoom around pointer",
                        "right drag    pan rack",
                    ];
                    for (i, row) in rows.iter().enumerate() {
                        screen_text(f, r, x, y + 2 + i as i32, row, TEXT);
                    }
                }
                _ => {}
            }
        };
        Modal.render(
            f,
            area,
            ModalProps {
                is_open: true,
                is_focused: true,
                area: panel,
                style: ModalStyle::with_bg(SURFACE),
                behavior: ModalBehavior {
                    close_on_backdrop: true,
                    ..Default::default()
                },
                on_close: Rc::new(|| Action::CloseOverlay),
                render_content: &mut content,
            },
        );
    }
}
fn overlay_count(s: &AppState) -> usize {
    match s.overlay {
        Overlay::Menu => MENU.len(),
        Overlay::Picker => s.available().len(),
        Overlay::MidiPart => match s.selected_module().and_then(|module| module.midi.as_ref()) {
            Some(MidiSource::File(clip)) => clip.song.parts.len(),
            _ => 0,
        },
        Overlay::MidiDevice => s.midi_devices.len() + 1,
        _ => 0,
    }
}

fn list_window(panel: Rect, count: usize, selected: usize) -> Range<usize> {
    let visible = usize::from(panel.height.saturating_sub(5)).min(count);
    let first = selected.saturating_sub(visible / 2).min(count - visible);
    first..first + visible
}

fn input_props(value: &str, overlay: Overlay) -> TextInputProps<'_, Action> {
    TextInputProps {
        value,
        placeholder: match overlay {
            Overlay::Value => "value",
            Overlay::MidiFile => "path to a .mid file…",
            _ => "search modules…",
        },
        is_focused: true,
        style: tui_dispatch_components::TextInputStyle {
            base: BaseStyle {
                bg: Some(Color::Rgb(49, 53, 61)),
                fg: Some(TEXT),
                border: None,
                padding: Padding::default(),
            },
            ..Default::default()
        },
        on_change: if overlay == Overlay::Picker {
            Rc::new(Action::Query)
        } else {
            Rc::new(Action::ValueText)
        },
        on_submit: Rc::new(|_| Action::ApplyValue),
        on_cursor_move: None,
        on_cancel: Some(Rc::new(|_| Action::CloseOverlay)),
    }
}
pub fn modal_rect(area: Rect, overlay: Overlay) -> Rect {
    let (w, h) = match overlay {
        Overlay::Help => (52, 25),
        Overlay::Value => (38, 10),
        Overlay::Picker => (55, 19),
        Overlay::MidiFile => (66, 10),
        Overlay::MidiPart | Overlay::MidiDevice => (55, 14),
        _ => (38, 18),
    };
    let width = w.min(area.width);
    let height = h.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    #[test]
    fn plugs_keep_downward_leads_while_the_free_cord_settles() {
        for (a, b) in [
            (Point::new(0., 0.), Point::new(100., 0.)),
            (Point::new(100., 28.), Point::new(0., 0.)),
            (Point::new(0., 0.), Point::new(0., 0.)),
        ] {
            let mut rope = Rope::new(a, b);
            for _ in 0..240 {
                rope.update(a, b, 1. / 60., false);
            }
            assert_eq!(rope.positions[0], a);
            assert_eq!(rope.positions[1], Point::new(a.x, a.y + PLUG_LEAD));
            assert_eq!(
                rope.positions[PARTICLES - 2],
                Point::new(b.x, b.y + PLUG_LEAD)
            );
            assert_eq!(rope.positions[PARTICLES - 1], b);
            assert!(rope
                .positions
                .iter()
                .all(|p| p.x.is_finite() && p.y.is_finite()));
        }
    }
}
