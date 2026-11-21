//! Block DSP and a bounded, allocation-free handoff to the audio callback.
use crate::{model::*, state::AppState};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::sync::{
    atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering},
    Arc,
};

pub const BLOCK: usize = 64;
use crate::monitor::{Capture, MonitorFeed};
const PORTS: usize = 4;
type Signals = [[f32; BLOCK]; PORTS];

pub struct Shared {
    pub identities: [AtomicU64; MAX_MODULES],
    pub parameters: [[AtomicU32; MAX_PARAMS]; MAX_MODULES],
    pub gates: [AtomicU16; MAX_MODULES],
    pub playing: AtomicBool,
    pub muted: AtomicBool,
    pub peak: AtomicU32,
    pub step: AtomicUsize,
    pub monitor: MonitorFeed,
    pub failed: AtomicBool,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            identities: std::array::from_fn(|_| AtomicU64::new(0)),
            parameters: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
            gates: std::array::from_fn(|_| AtomicU16::new(0xffff)),
            playing: AtomicBool::new(true),
            muted: AtomicBool::new(false),
            peak: AtomicU32::new(0),
            step: AtomicUsize::new(0),
            monitor: MonitorFeed::default(),
            failed: AtomicBool::new(false),
        }
    }
}
impl Shared {
    pub fn sync(&self, s: &AppState) {
        for slot in 0..MAX_MODULES {
            if let Some(m) = s.patch.modules.iter().find(|m| m.slot as usize == slot) {
                for (i, v) in m.values.iter().enumerate() {
                    self.parameters[slot][i].store(v.to_bits(), Ordering::Relaxed);
                }
                self.gates[slot].store(m.gates, Ordering::Relaxed);
                self.identities[slot].store(m.id.0, Ordering::Release);
            } else {
                self.identities[slot].store(0, Ordering::Release);
            }
        }
        self.playing.store(s.playing, Ordering::Relaxed);
        self.muted.store(s.muted, Ordering::Relaxed);
    }
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
}

pub struct ProcessBlock<'a> {
    pub inputs: &'a Signals,
    pub outputs: &'a mut Signals,
    pub sample_rate: f32,
    pub playing: bool,
    pub step: &'a mut usize,
}
pub trait AudioProcessor: Send {
    fn set_parameter(&mut self, id: ParamId, normalized: f32);
    fn process(&mut self, block: ProcessBlock<'_>);
}
#[derive(Clone, Copy)]
struct Edge {
    node: usize,
    output: usize,
    input: usize,
}
pub struct Node {
    id: ModuleId,
    slot: usize,
    kind: ModuleKind,
    enabled: bool,
    edges: Vec<Edge>,
    scope: Option<(Capture, Arc<MonitorFeed>)>,
    target: [f32; MAX_PARAMS],
    current: [f32; MAX_PARAMS],
    phase: f32,
    filter: [f32; 2],
    envelope: f32,
    stage: u8,
    gate: bool,
    release_step: f32,
    gates: u16,
    step: usize,
}
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.
    } else if t > 1. - dt {
        let x = (t - 1.) / dt;
        x * x + x + x + 1.
    } else {
        0.
    }
}
fn wave(phase: f32, dt: f32, kind: usize) -> f32 {
    match kind {
        1 => 2. * phase - 1. - poly_blep(phase, dt),
        2 => {
            (if phase < 0.5 { 1. } else { -1. }) + poly_blep(phase, dt)
                - poly_blep((phase + 0.5).fract(), dt)
        }
        3 => 1. - 4. * (phase - 0.5).abs(),
        _ => (phase * std::f32::consts::TAU).sin(),
    }
}
impl AudioProcessor for Node {
    fn set_parameter(&mut self, id: ParamId, value: f32) {
        if let Some(spec) = self.kind.spec().parameters.get(id.0 as usize) {
            self.target[id.0 as usize] = spec.scale.physical(value);
        }
    }
    fn process(&mut self, b: ProcessBlock<'_>) {
        if self.kind == ModuleKind::Oscillograph {
            b.outputs[1].copy_from_slice(&b.inputs[0]);
            if let Some((capture, feed)) = &mut self.scope {
                capture.push(&b.inputs[0], b.sample_rate, feed);
            }
            return;
        }
        let sr = b.sample_rate;
        let smooth = 1. - (-1. / (0.012 * sr)).exp();
        let count = self.kind.spec().parameters.len();
        let waveform = self.target[2].round() as usize;
        let attack = 1. / (self.target[0].max(0.002) * sr);
        let sustain = self.target[2] * 0.01;
        let decay = (1. - sustain) / (self.target[1].max(0.005) * sr);
        for i in 0..BLOCK {
            for p in 0..count {
                self.current[p] += (self.target[p] - self.current[p]) * smooth;
            }
            let p = &self.current;
            let a = b.inputs[0][i];
            let cv = b.inputs[1][i];
            match self.kind {
                ModuleKind::Oscillator => {
                    let frequency =
                        (p[0] * 2_f32.powf(a + cv * 0.25 + p[1] / 12.)).clamp(1., sr * 0.45);
                    let dt = frequency / sr;
                    b.outputs[2][i] = wave(self.phase, dt, waveform) * 0.65;
                    self.phase = (self.phase + dt).fract();
                }
                ModuleKind::Lfo => {
                    if a > 0.5 && !self.gate {
                        self.phase = 0.;
                    }
                    self.gate = a > 0.5;
                    b.outputs[1][i] = wave(self.phase, p[0] / sr, waveform) * p[1] * 0.01;
                    self.phase = (self.phase + p[0] / sr).fract();
                }
                ModuleKind::Filter => {
                    // Topology-preserving state variable low-pass, bounded below Nyquist.
                    let frequency = (p[0] * 2_f32.powf(cv * p[3])).clamp(20., sr * 0.4);
                    let g = (std::f32::consts::PI * frequency / sr).tan();
                    let k = 2. - 1.9 * (p[1] / 100.);
                    let a1 = 1. / (1. + g * (g + k));
                    let a2 = g * a1;
                    let a3 = g * a2;
                    let v3 = (a * p[2]).tanh() - self.filter[1];
                    let v1 = a1 * self.filter[0] + a2 * v3;
                    let v2 = self.filter[1] + a2 * self.filter[0] + a3 * v3;
                    self.filter = [2. * v1 - self.filter[0], 2. * v2 - self.filter[1]];
                    b.outputs[2][i] = v2;
                }
                ModuleKind::Amplifier => {
                    b.outputs[2][i] = a * (cv.max(0.) * p[1] * 0.01).clamp(0., 2.) * p[0] * 0.01
                }
                ModuleKind::Envelope => {
                    let gate = a > 0.5;
                    if gate && !self.gate {
                        self.stage = 1;
                    }
                    if !gate && self.gate {
                        self.stage = 4;
                        self.release_step = self.envelope / (self.target[3].max(0.005) * sr);
                    }
                    self.gate = gate;
                    match self.stage {
                        1 => {
                            self.envelope += attack;
                            if self.envelope >= 1. {
                                self.envelope = 1.;
                                self.stage = 2;
                            }
                        }
                        2 => {
                            self.envelope -= decay;
                            if self.envelope <= sustain {
                                self.envelope = sustain;
                                self.stage = 3;
                            }
                        }
                        3 => self.envelope = sustain,
                        4 => {
                            self.envelope = (self.envelope - self.release_step).max(0.);
                            if self.envelope == 0. {
                                self.stage = 0;
                            }
                        }
                        _ => {}
                    }
                    b.outputs[1][i] = self.envelope;
                }
                ModuleKind::Sequencer => {
                    if b.playing {
                        self.phase += self.target[0] / 60. * 4. / sr;
                        if self.phase >= 1. {
                            self.phase -= 1.;
                            self.step = (self.step + 1) % 16;
                        }
                    }
                    *b.step = self.step;
                    b.outputs[0][i] = self.target[2 + self.step].round() / 12.;
                    b.outputs[1][i] = if b.playing
                        && self.phase < self.target[1] * 0.01
                        && (self.gates & (1 << self.step)) != 0
                    {
                        1.
                    } else {
                        0.
                    };
                }
                ModuleKind::Oscillograph => unreachable!(),
                ModuleKind::Output => b.outputs[0][i] = a * p[0] * 0.01,
            }
        }
    }
}

pub struct Engine {
    nodes: Vec<Node>,
    signals: Vec<Signals>,
    sample_rate: f32,
    pub step: usize,
    gain: f32,
}
impl Engine {
    pub fn compile(patch: &Patch, sample_rate: f32) -> Result<Self, String> {
        patch.validate()?;
        if !sample_rate.is_finite() || sample_rate < 8000. {
            return Err("Invalid sample rate".into());
        }
        let order = patch.order()?;
        let nodes = order
            .iter()
            .map(|id| {
                let m = patch.module(*id).unwrap();
                let mut values = [0.; MAX_PARAMS];
                for (i, v) in m.values.iter().enumerate() {
                    values[i] = m.kind.spec().parameters[i].scale.physical(*v);
                }
                Node {
                    id: *id,
                    slot: m.slot as usize,
                    kind: m.kind,
                    enabled: true,
                    scope: None,
                    edges: patch
                        .cables
                        .iter()
                        .filter(|c| c.to.module == *id)
                        .map(|c| Edge {
                            node: order.iter().position(|id| *id == c.from.module).unwrap(),
                            output: c.from.port.0 as usize,
                            input: c.to.port.0 as usize,
                        })
                        .collect(),
                    target: values,
                    current: values,
                    phase: 0.,
                    filter: [0.; 2],
                    envelope: 0.,
                    stage: 0,
                    gate: false,
                    release_step: 0.,
                    gates: m.gates,
                    step: 0,
                }
            })
            .collect();
        Ok(Self {
            nodes,
            signals: vec![[[0.; BLOCK]; PORTS]; order.len()],
            sample_rate,
            step: 0,
            gain: 0.,
        })
    }
    pub(crate) fn attach_scopes(&mut self, topology: u64) -> ScopeFeeds {
        let mut feeds = Vec::new();
        for node in &mut self.nodes {
            if node.kind == ModuleKind::Oscillograph && !node.edges.is_empty() {
                let feed = Arc::new(MonitorFeed::default());
                node.scope = Some((Capture::default(), feed.clone()));
                feeds.push((node.id, feed));
            }
        }
        ScopeFeeds { topology, feeds }
    }
    pub fn refresh(&mut self, shared: &Shared) {
        for node in &mut self.nodes {
            node.enabled = shared.identities[node.slot].load(Ordering::Acquire) == node.id.0;
            if node.enabled {
                for p in 0..node.kind.spec().parameters.len() {
                    node.set_parameter(
                        ParamId(p as u8),
                        f32::from_bits(shared.parameters[node.slot][p].load(Ordering::Relaxed)),
                    );
                }
                node.gates = shared.gates[node.slot].load(Ordering::Relaxed);
            }
        }
    }
    pub fn process(&mut self, playing: bool, muted: bool) -> [f32; BLOCK] {
        let mut mix = [0.; BLOCK];
        for index in 0..self.nodes.len() {
            let mut inputs = [[0.; BLOCK]; PORTS];
            let spec = self.nodes[index].kind.spec();
            for (p, port) in spec.ports.iter().enumerate() {
                if port.direction == PortDirection::Input
                    && !self.nodes[index].edges.iter().any(|e| e.input == p)
                {
                    inputs[p].fill(port.normal);
                }
            }
            for edge in &self.nodes[index].edges {
                for (i, v) in inputs[edge.input].iter_mut().enumerate() {
                    *v += self.signals[edge.node][edge.output][i];
                }
            }
            self.signals[index] = [[0.; BLOCK]; PORTS];
            if self.nodes[index].enabled {
                self.nodes[index].process(ProcessBlock {
                    inputs: &inputs,
                    outputs: &mut self.signals[index],
                    sample_rate: self.sample_rate,
                    playing,
                    step: &mut self.step,
                });
            }
            if self.nodes[index].kind == ModuleKind::Output {
                for (i, v) in mix.iter_mut().enumerate() {
                    *v += self.signals[index][0][i];
                }
            }
        }
        let target = if muted { 0. } else { 1. };
        let coefficient = 1. - (-1. / (0.005 * self.sample_rate)).exp();
        for v in &mut mix {
            self.gain += (target - self.gain) * coefficient;
            *v = (*v * self.gain).clamp(-0.98, 0.98);
            if !v.is_finite() {
                *v = 0.;
            }
        }
        mix
    }
    fn inherit(&mut self, old: &Self) {
        for node in &mut self.nodes {
            if let Some(prev) = old
                .nodes
                .iter()
                .find(|n| n.id == node.id && n.kind == node.kind)
            {
                node.phase = prev.phase;
                node.filter = prev.filter;
                node.envelope = prev.envelope;
                node.stage = prev.stage;
                node.gate = prev.gate;
                node.release_step = prev.release_step;
                node.current = prev.current;
                node.step = prev.step;
            }
        }
        self.gain = old.gain;
        self.step = old.step;
    }
}

struct Renderer {
    engine: Box<Engine>,
    incoming: Consumer<Box<Engine>>,
    retired: Producer<Box<Engine>>,
    pending_retired: Option<Box<Engine>>,
    shared: Arc<Shared>,
    block: [f32; BLOCK],
    cursor: usize,
    capture: Capture,
}
impl Renderer {
    fn next(&mut self) -> f32 {
        if self.cursor == BLOCK {
            if let Some(old) = self.pending_retired.take() {
                if let Err(PushError::Full(old)) = self.retired.push(old) {
                    self.pending_retired = Some(old);
                }
            }
            if self.pending_retired.is_none() {
                if let Ok(mut next) = self.incoming.pop() {
                    next.inherit(&self.engine);
                    self.pending_retired = Some(std::mem::replace(&mut self.engine, next));
                }
            }
            self.engine.refresh(&self.shared);
            self.block = self.engine.process(
                self.shared.playing.load(Ordering::Relaxed),
                self.shared.muted.load(Ordering::Relaxed),
            );
            self.capture
                .push(&self.block, self.engine.sample_rate, &self.shared.monitor);
            self.shared.peak.store(
                self.block
                    .iter()
                    .fold(0_f32, |a, v| a.max(v.abs()))
                    .to_bits(),
                Ordering::Relaxed,
            );
            self.shared.step.store(self.engine.step, Ordering::Relaxed);
            self.cursor = 0;
        }
        let value = self.block[self.cursor];
        self.cursor += 1;
        value
    }
}
pub struct ScopeFeeds {
    topology: u64,
    feeds: Vec<(ModuleId, Arc<MonitorFeed>)>,
}
impl ScopeFeeds {
    pub fn input(&self, topology: u64, module: ModuleId) -> Option<&MonitorFeed> {
        if topology != self.topology {
            return None;
        }
        self.feeds
            .iter()
            .find(|(id, _)| *id == module)
            .map(|(_, feed)| feed.as_ref())
    }
}
pub struct Audio {
    pub scopes: ScopeFeeds,
    // Stop the callback before dropping either queue on the UI thread.
    _stream: cpal::Stream,
    producer: Producer<Box<Engine>>,
    retired: Consumer<Box<Engine>>,
    sample_rate: f32,
    pub shared: Arc<Shared>,
}
impl Audio {
    pub fn start(s: &AppState) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output device; use --silent to edit without audio")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate().0 as f32;
        let shared = Arc::new(Shared::default());
        shared.sync(s);
        let (producer, incoming) = RingBuffer::new(2);
        let (retired_tx, retired) = RingBuffer::new(2);
        let mut engine = Box::new(Engine::compile(&s.patch, rate)?);
        let scopes = engine.attach_scopes(s.topology);
        let renderer = Renderer {
            engine,
            incoming,
            retired: retired_tx,
            pending_retired: None,
            shared: shared.clone(),
            block: [0.; BLOCK],
            cursor: BLOCK,
            capture: Capture::default(),
        };
        let format = config.sample_format();
        let config: cpal::StreamConfig = config.into();
        let error_shared = shared.clone();
        let error = move |_: cpal::StreamError| {
            error_shared.failed.store(true, Ordering::Relaxed);
        };
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, renderer, error),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, renderer, error),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, renderer, error),
            _ => return Err(format!("Unsupported audio format: {format:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            scopes,
            producer,
            retired,
            sample_rate: rate,
            shared,
        })
    }
    pub fn update(&mut self, s: &AppState, topology_changed: bool) -> Result<bool, String> {
        while self.retired.pop().is_ok() {}
        self.shared.sync(s);
        if topology_changed {
            if self.producer.slots() == 0 {
                return Ok(false);
            }
            let mut engine = Box::new(Engine::compile(&s.patch, self.sample_rate)?);
            self.scopes = engine.attach_scopes(s.topology);
            return Ok(self.producer.push(engine).is_ok());
        }
        Ok(true)
    }
}
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut renderer: Renderer,
    error: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let channels = config.channels as usize;
    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            for frame in data.chunks_mut(channels) {
                let v = T::from_sample(renderer.next());
                frame.fill(v);
            }
        },
        error,
        None,
    )
}

pub fn write_wav(
    path: &std::path::Path,
    patch: &Patch,
    seconds: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    if !seconds.is_finite() || !(0.01..=300.).contains(&seconds) {
        return Err("Duration must be 0.01–300 seconds".into());
    }
    let rate = 48000_u32;
    let samples = (seconds * rate as f32) as usize;
    let bytes = (samples * 2) as u32;
    let mut writer = std::io::BufWriter::new(std::fs::File::create(path)?);
    writer.write_all(b"RIFF")?;
    writer.write_all(&(36 + bytes).to_le_bytes())?;
    writer.write_all(b"WAVEfmt ")?;
    writer.write_all(&16_u32.to_le_bytes())?;
    writer.write_all(&1_u16.to_le_bytes())?;
    writer.write_all(&1_u16.to_le_bytes())?;
    writer.write_all(&rate.to_le_bytes())?;
    writer.write_all(&(rate * 2).to_le_bytes())?;
    writer.write_all(&2_u16.to_le_bytes())?;
    writer.write_all(&16_u16.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&bytes.to_le_bytes())?;
    let mut engine = Engine::compile(patch, rate as f32)?;
    let mut written = 0;
    while written < samples {
        for v in engine
            .process(true, false)
            .into_iter()
            .take(samples - written)
        {
            writer.write_all(&((v * i16::MAX as f32) as i16).to_le_bytes())?;
            written += 1;
        }
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod realtime_tests {
    use super::*;

    #[test]
    fn callback_does_not_allocate_or_free_even_when_retirement_queue_is_full() {
        let s = AppState::default();
        let shared = Arc::new(Shared::default());
        shared.sync(&s);
        let (mut producer, incoming) = RingBuffer::new(2);
        let (retired_tx, _retired) = RingBuffer::new(1);
        let mut renderer = Renderer {
            engine: Box::new(Engine::compile(&s.patch, 48000.).unwrap()),
            incoming,
            retired: retired_tx,
            pending_retired: None,
            shared,
            block: [0.; BLOCK],
            cursor: BLOCK,
            capture: Capture::default(),
        };
        for _ in 0..2 {
            assert!(producer
                .push(Box::new(Engine::compile(&s.patch, 48000.).unwrap()))
                .is_ok());
        }
        let counts = crate::tests::count_heap(|| {
            for _ in 0..BLOCK * 48 {
                renderer.next();
            }
        });
        assert_eq!(counts, (0, 0));
        assert!(renderer.pending_retired.is_some());
        assert!(renderer.block.iter().all(|v| v.is_finite()));
    }
}
