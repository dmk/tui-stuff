use crate::midi::MidiSource;
use serde::{Deserialize, Serialize};

pub const RACK_HEIGHT: i32 = 24;
pub const ROW_PITCH: i32 = 28;
pub const MAX_MODULES: usize = 64;
pub const MAX_PARAMS: usize = 24;
pub const MAX_CABLES: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

// IDs never get reused, including after undo. Slots are storage addresses only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModuleId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ParamId(pub u8);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PortId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModuleKind {
    Oscillator,
    Filter,
    Amplifier,
    Envelope,
    Lfo,
    Sequencer,
    Output,
    Oscillograph,
    MidiFile,
    Delay,
    Clock,
    Noise,
    MidiIn,
}
impl ModuleKind {
    pub const ALL: [Self; 13] = [
        Self::Oscillator,
        Self::Filter,
        Self::Amplifier,
        Self::Envelope,
        Self::Lfo,
        Self::Sequencer,
        Self::Output,
        Self::Oscillograph,
        Self::MidiFile,
        Self::Delay,
        Self::Clock,
        Self::Noise,
        Self::MidiIn,
    ];
    pub fn spec(self) -> &'static ModuleSpec {
        crate::catalog::spec(self)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ParamScale {
    Linear { min: f32, max: f32 },
    Integer { min: u8, max: u8 },
    Logarithmic { min: f32, max: f32 },
    Bipolar { extent: f32 },
    Stepped { labels: &'static [&'static str] },
}
impl ParamScale {
    pub fn physical(self, n: f32) -> f32 {
        let n = n.clamp(0., 1.);
        match self {
            Self::Linear { min, max } => min + n * (max - min),
            Self::Integer { min, max } => f32::from(min) + (n * f32::from(max - min)).round(),
            Self::Logarithmic { min, max } => min * (max / min).powf(n),
            Self::Bipolar { extent } => (n * 2. - 1.) * extent,
            Self::Stepped { labels } => (n * labels.len().saturating_sub(1) as f32).round(),
        }
    }
    pub fn normalized(self, value: f32) -> f32 {
        match self {
            Self::Linear { min, max } => (value - min) / (max - min),
            Self::Integer { min, max } => {
                (value.round() - f32::from(min)) / f32::from((max - min).max(1))
            }
            Self::Logarithmic { min, max } => (value.max(min) / min).ln() / (max / min).ln(),
            Self::Bipolar { extent } => (value / extent + 1.) * 0.5,
            Self::Stepped { labels } => value / labels.len().saturating_sub(1).max(1) as f32,
        }
        .clamp(0., 1.)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ParamSpec {
    pub name: &'static str,
    pub unit: &'static str,
    pub default: f32,
    pub scale: ParamScale,
    /// Normalized adjustment quantum; zero denotes a continuous parameter.
    pub quantum: f32,
}
impl ParamSpec {
    pub fn label(&self, n: f32) -> String {
        let v = self.scale.physical(n);
        if let ParamScale::Stepped { labels } = self.scale {
            return labels[v as usize].into();
        }
        if matches!(self.scale, ParamScale::Integer { .. }) {
            return format!("{v:.0} {}", self.unit).trim_end().to_owned();
        }
        if self.unit == "Hz" && v >= 1000. {
            format!("{:.2} kHz", v / 1000.)
        } else if self.unit == "s" && v < 1. {
            format!("{:.0} ms", v * 1000.)
        } else if self.unit == "%" {
            format!("{:.0}%", v)
        } else {
            format!("{v:.2} {}", self.unit).trim_end().into()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortDirection {
    Input,
    Output,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Audio,
    Control,
    Gate,
    Trigger,
}
#[derive(Clone, Copy, Debug)]
pub struct PortSpec {
    pub name: &'static str,
    pub direction: PortDirection,
    pub signal: SignalKind,
    pub normal: f32,
    pub mixes: bool,
}
impl PortSpec {
    pub fn accepts(&self, source: &Self) -> bool {
        self.direction == PortDirection::Input
            && source.direction == PortDirection::Output
            && (self.signal == source.signal
                || matches!(
                    (self.signal, source.signal),
                    (SignalKind::Control, SignalKind::Gate | SignalKind::Trigger)
                        | (SignalKind::Gate, SignalKind::Trigger)
                ))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Run,
    Mute,
    LoadMidi,
    MidiPart,
    MidiDevice,
    Toggle(ParamId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Knob(ParamId),
    Slider(ParamId),
    Switch(ParamId),
    Button(ButtonKind),
    Port(PortId),
    Meter,
    Steps,
}
impl ControlKind {
    pub fn size(self) -> (i32, i32) {
        match self {
            Self::Knob(_) => (9, 6),
            Self::Slider(_) => (7, 6),
            Self::Switch(_) => (9, 3),
            Self::Button(_) => (8, 3),
            Self::Port(_) => (7, 3),
            Self::Meter => (8, 7),
            Self::Steps => (32, 8),
        }
    }
    pub fn param(self) -> Option<ParamId> {
        match self {
            Self::Knob(p) | Self::Slider(p) | Self::Switch(p) => Some(p),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ControlPlacement {
    pub x: i32,
    pub y: i32,
    pub kind: ControlKind,
}
#[derive(Debug)]
pub struct ModuleSpec {
    pub name: &'static str,
    pub subtitle: &'static str,
    pub width: u16,
    pub accent: (u8, u8, u8),
    pub parameters: &'static [ParamSpec],
    pub ports: &'static [PortSpec],
    pub controls: &'static [ControlPlacement],
}
pub trait ModuleDefinition: 'static {
    const KIND: ModuleKind;
    fn spec() -> &'static ModuleSpec {
        Self::KIND.spec()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub id: ModuleId,
    pub slot: u8,
    pub kind: ModuleKind,
    pub x: i32,
    pub row: i32,
    pub values: Vec<f32>,
    pub gates: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<MidiSource>,
}
impl Module {
    pub fn new(id: ModuleId, slot: u8, kind: ModuleKind, x: i32, row: i32) -> Self {
        Self {
            id,
            slot,
            kind,
            x,
            row,
            values: kind.spec().parameters.iter().map(|p| p.default).collect(),
            gates: 0xffff,
            midi: None,
        }
    }
    pub fn origin(&self) -> Point {
        Point::new(self.x as f32, (self.row * ROW_PITCH) as f32)
    }
    pub(crate) fn accepts_midi(&self, source: Option<&MidiSource>) -> bool {
        match (source, self.kind) {
            (None, ModuleKind::MidiFile | ModuleKind::MidiIn) => true,
            (Some(MidiSource::File(clip)), ModuleKind::MidiFile) => clip.valid(),
            (Some(MidiSource::Device(device)), ModuleKind::MidiIn) => device.valid(),
            _ => false,
        }
    }
    pub fn port_position(&self, port: PortId) -> Option<Point> {
        self.kind.spec().controls.iter().find_map(|c| {
            if c.kind == ControlKind::Port(port) {
                let o = self.origin();
                Some(Point::new(o.x + c.x as f32 + 3., o.y + c.y as f32 + 1.))
            } else {
                None
            }
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoint {
    pub module: ModuleId,
    pub port: PortId,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cable {
    pub id: u64,
    pub from: Endpoint,
    pub to: Endpoint,
    pub color: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub version: u8,
    #[serde(deserialize_with = "load_modules")]
    pub modules: Vec<Module>,
    pub cables: Vec<Cable>,
}
fn load_modules<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Module>, D::Error> {
    let mut modules = Vec::<Module>::deserialize(deserializer)?;
    for module in &mut modules {
        // The original Oscillograph stored only its time window.
        if module.kind == ModuleKind::Oscillograph && module.values.len() == 1 {
            module
                .values
                .extend(module.kind.spec().parameters[1..].iter().map(|p| p.default));
        }
    }
    Ok(modules)
}

impl Patch {
    pub fn module(&self, id: ModuleId) -> Option<&Module> {
        self.modules.iter().find(|m| m.id == id)
    }
    pub fn module_mut(&mut self, id: ModuleId) -> Option<&mut Module> {
        self.modules.iter_mut().find(|m| m.id == id)
    }
    pub fn port(&self, e: Endpoint) -> Option<&'static PortSpec> {
        self.module(e.module)?
            .kind
            .spec()
            .ports
            .get(e.port.0 as usize)
    }
    pub fn position(&self, e: Endpoint) -> Option<Point> {
        self.module(e.module)?.port_position(e.port)
    }
    pub fn connect(&mut self, a: Endpoint, b: Endpoint, id: u64) -> Result<(), String> {
        let (from, to) = if self
            .port(a)
            .is_some_and(|p| p.direction == PortDirection::Output)
        {
            (a, b)
        } else {
            (b, a)
        };
        let source = self.port(from).ok_or("Missing source jack")?;
        let target = self.port(to).ok_or("Missing destination jack")?;
        if !target.accepts(source) {
            return Err("These signal types cannot be connected".into());
        }
        if from.module == to.module {
            return Err("Feedback needs a delay module; cycles are not supported yet".into());
        }
        let mut trial = self.clone();
        if !target.mixes {
            trial.cables.retain(|c| c.to != to);
        }
        if trial.cables.iter().any(|c| c.from == from && c.to == to) {
            return Ok(());
        }
        if trial.cables.len() >= MAX_CABLES {
            return Err("Cable limit reached (128)".into());
        }
        trial.cables.push(Cable {
            id,
            from,
            to,
            color: (id % 5) as u8,
        });
        trial.order()?;
        *self = trial;
        Ok(())
    }
    pub fn order(&self) -> Result<Vec<ModuleId>, String> {
        let mut result = Vec::with_capacity(self.modules.len());
        loop {
            let before = result.len();
            for m in &self.modules {
                if !result.contains(&m.id)
                    && self
                        .cables
                        .iter()
                        .filter(|c| c.to.module == m.id)
                        .all(|c| result.contains(&c.from.module))
                {
                    result.push(m.id);
                }
            }
            if result.len() == self.modules.len() {
                return Ok(result);
            }
            if before == result.len() {
                return Err("Feedback cycles are not supported yet".into());
            }
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 || self.modules.len() > MAX_MODULES || self.cables.len() > MAX_CABLES {
            return Err("Unsupported patch version or patch exceeds capacity".into());
        }
        for (i, m) in self.modules.iter().enumerate() {
            if m.id.0 == 0
                || m.id.0 == u64::MAX
                || m.slot as usize >= MAX_MODULES
                || m.x.abs_diff(0) > 1_000_000
                || m.row.abs_diff(0) > 10_000
                || self.modules[..i]
                    .iter()
                    .any(|other| other.id == m.id || other.slot == m.slot)
                || m.values.len() != m.kind.spec().parameters.len()
                || m.values
                    .iter()
                    .any(|v| !v.is_finite() || !(0. ..=1.).contains(v))
            {
                return Err("Patch contains invalid module data".into());
            }
            if m.midi.is_some() && !m.accepts_midi(m.midi.as_ref()) {
                return Err("Patch contains invalid MIDI data".into());
            }
        }
        for (i, c) in self.cables.iter().enumerate() {
            let target = self.port(c.to).ok_or("Missing cable destination")?;
            let source = self.port(c.from).ok_or("Missing cable source")?;
            if !target.accepts(source)
                || c.id == u64::MAX
                || self.cables[..i].iter().any(|old| {
                    old.id == c.id || (old.to == c.to && (!target.mixes || old.from == c.from))
                })
            {
                return Err("Patch contains invalid cable data".into());
            }
        }
        self.order()?;
        Ok(())
    }
    pub fn demo() -> Self {
        let mut patch = Self {
            version: 1,
            modules: vec![
                Module::new(ModuleId(1), 0, ModuleKind::Oscillator, 0, 0),
                Module::new(ModuleId(2), 1, ModuleKind::Filter, 26, 0),
                Module::new(ModuleId(3), 2, ModuleKind::Amplifier, 52, 0),
                Module::new(ModuleId(4), 3, ModuleKind::Output, 74, 0),
                Module::new(ModuleId(5), 4, ModuleKind::Sequencer, 0, 1),
                Module::new(ModuleId(6), 5, ModuleKind::Envelope, 42, 1),
                Module::new(ModuleId(7), 6, ModuleKind::Lfo, 70, 1),
            ],
            cables: vec![],
        };
        for (i, (a, ap, b, bp)) in [
            (1, 2, 2, 0),
            (2, 2, 3, 0),
            (3, 2, 4, 0),
            (5, 0, 1, 0),
            (5, 1, 6, 0),
            (6, 1, 3, 1),
            (7, 1, 2, 1),
        ]
        .into_iter()
        .enumerate()
        {
            patch
                .connect(
                    Endpoint {
                        module: ModuleId(a),
                        port: PortId(ap),
                    },
                    Endpoint {
                        module: ModuleId(b),
                        port: PortId(bp),
                    },
                    i as u64 + 1,
                )
                .unwrap();
        }
        patch
    }
}
