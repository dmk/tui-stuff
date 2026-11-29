//! Processors with module-specific state kept outside the rack and graph code.
use crate::{
    audio::{ProcessBlock, BLOCK},
    midi::{LiveFeed, MidiClip, MidiSource, Note},
    model::{Module, ModuleKind},
};
use std::sync::Arc;

pub(crate) enum Processor {
    Delay(Delay),
    Clock(Clock),
    Noise(Noise),
    Sequencer(Sequencer),
    MidiFile(ClipPlayer),
    MidiIn(LivePlayer),
}

impl Processor {
    pub fn new(module: &Module, sample_rate: f32) -> Option<Self> {
        Some(match module.kind {
            ModuleKind::Delay => Self::Delay(Delay::new(sample_rate)),
            ModuleKind::Clock => Self::Clock(Clock::default()),
            ModuleKind::Noise => Self::Noise(Noise::new(module.id.0)),
            ModuleKind::Sequencer => Self::Sequencer(Sequencer::default()),
            ModuleKind::MidiFile => Self::MidiFile(ClipPlayer::new(match &module.midi {
                Some(MidiSource::File(clip)) => Some(clip.clone()),
                _ => None,
            })),
            ModuleKind::MidiIn => Self::MidiIn(LivePlayer::default()),
            _ => return None,
        })
    }

    pub fn process(
        &mut self,
        block: ProcessBlock<'_>,
        target: &[f32],
        current: &mut [f32],
        gates: u16,
    ) {
        match self {
            Self::Delay(delay) => {
                let smooth = smoothing(block.sample_rate);
                for i in 0..BLOCK {
                    smooth_params(current, target, smooth);
                    block.outputs[1][i] = delay.next(
                        block.inputs[0][i],
                        current[0] * 0.001 * block.sample_rate,
                        current[1] * 0.01,
                        current[2] * 0.01,
                    );
                }
            }
            Self::Clock(clock) => clock.process(block, target[0]),
            Self::Sequencer(seq) => seq.process(block, target, gates),
            Self::Noise(noise) => {
                let smooth = smoothing(block.sample_rate);
                for i in 0..BLOCK {
                    smooth_params(current, target, smooth);
                    let [white, pink] = noise.next();
                    let level = current[0] * 0.01;
                    block.outputs[0][i] = white * level;
                    block.outputs[1][i] = pink * level;
                }
            }
            Self::MidiFile(player) => player.process(block, target[0] >= 0.5),
            Self::MidiIn(player) => player.process(block, target[0].round() as usize - 1),
        }
    }

    pub fn inherit(&mut self, old: &mut Self) {
        match (self, old) {
            (Self::Delay(new), Self::Delay(old)) => std::mem::swap(new, old),
            (Self::Clock(new), Self::Clock(old)) => *new = *old,
            (Self::Noise(new), Self::Noise(old)) => *new = *old,
            (Self::Sequencer(new), Self::Sequencer(old)) => *new = *old,
            (Self::MidiFile(new), Self::MidiFile(old)) => new.inherit(old),
            (Self::MidiIn(new), Self::MidiIn(old)) => new.inherit(old),
            _ => {}
        }
    }
}

pub(crate) fn smoothing(sample_rate: f32) -> f32 {
    1. - (-1. / (0.012 * sample_rate)).exp()
}

pub(crate) fn smooth_params(current: &mut [f32], target: &[f32], amount: f32) {
    for (current, &target) in current.iter_mut().zip(target) {
        *current += (target - *current) * amount;
    }
}

pub(crate) struct Delay {
    buffer: Vec<f32>,
    write: usize,
}

impl Delay {
    fn new(sample_rate: f32) -> Self {
        Self {
            buffer: vec![0.; (2. * sample_rate).ceil() as usize + 2],
            write: 0,
        }
    }

    fn next(&mut self, input: f32, samples: f32, feedback: f32, mix: f32) -> f32 {
        let len = self.buffer.len();
        let offset = samples as usize;
        let first = (self.write + len - offset) % len;
        let second = (first + len - 1) % len;
        let wet = self.buffer[first] + samples.fract() * (self.buffer[second] - self.buffer[first]);
        self.buffer[self.write] = input + wet * feedback;
        self.write = (self.write + 1) % len;
        input + (wet - input) * mix
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Clock {
    phase: f64,
}

impl Clock {
    fn process(&mut self, block: ProcessBlock<'_>, bpm: f32) {
        if !block.playing {
            self.phase = 0.;
            return;
        }
        let beats_per_second = f64::from(bpm) / 60.;
        let step = beats_per_second / f64::from(block.sample_rate);
        for i in 0..BLOCK {
            for (port, division) in [1., 2., 4.].into_iter().enumerate() {
                let high = (self.phase * division).fract() < (beats_per_second * division * 0.005);
                block.outputs[port][i] = f32::from(high);
            }
            self.phase = (self.phase + step).fract();
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Sequencer {
    phase: f32,
    step: usize,
    clock: SequencerClock,
}

impl Sequencer {
    fn process(&mut self, block: ProcessBlock<'_>, target: &[f32], gates: u16) {
        let external = block.connected[2];
        if !external || !block.playing {
            self.clock = SequencerClock::default();
        }
        if external && !block.playing {
            self.step = 0;
        }
        let rate = target[0] / 60. * 4. / block.sample_rate;
        for i in 0..BLOCK {
            let mut phase = f32::INFINITY;
            if block.playing {
                phase = if external {
                    self.clock.phase(
                        block.inputs[2][i] > 0.5,
                        block.transport_frame + i as u64,
                        rate,
                        &mut self.step,
                    )
                } else {
                    self.phase += rate;
                    if self.phase >= 1. {
                        self.phase -= 1.;
                        self.step = (self.step + 1) % 16;
                    }
                    self.phase
                };
            }
            *block.step = self.step;
            block.outputs[0][i] = target[2 + self.step].round() / 12.;
            block.outputs[1][i] =
                f32::from(phase < target[1] * 0.01 && (gates & (1 << self.step)) != 0);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct SequencerClock {
    high: bool,
    last_tick: Option<u64>,
    period: Option<u64>,
}

impl SequencerClock {
    fn phase(&mut self, high: bool, frame: u64, nominal_rate: f32, step: &mut usize) -> f32 {
        let rising = high && !self.high;
        self.high = high;
        if rising {
            match self.last_tick.replace(frame) {
                Some(last) => {
                    self.period = Some(frame - last);
                    *step = (*step + 1) % 16;
                }
                None => *step = 0,
            }
        }
        let Some(last_tick) = self.last_tick else {
            return f32::INFINITY;
        };
        let rate = self
            .period
            .map_or(nominal_rate, |period| 1. / period as f32);
        (frame - last_tick) as f32 * rate
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Noise {
    random: u32,
    index: u32,
    bands: [f32; 12],
    sum: f32,
}

impl Noise {
    fn new(seed: u64) -> Self {
        let seed = (seed ^ (seed >> 32)) as u32;
        let mut noise = Self {
            random: seed.wrapping_mul(0x9e37_79b9).max(1),
            index: 0,
            bands: [0.; 12],
            sum: 0.,
        };
        for index in 0..noise.bands.len() {
            noise.bands[index] = noise.white();
        }
        noise.sum = noise.bands.iter().sum();
        noise
    }

    fn white(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        (self.random >> 8) as f32 / 8_388_608. - 1.
    }

    fn next(&mut self) -> [f32; 2] {
        // Update each successive pink-noise band at half the rate of the last.
        self.index = self.index.wrapping_add(1);
        let band = self.index.trailing_zeros() as usize;
        if band < self.bands.len() {
            let sample = self.white();
            self.sum += sample - self.bands[band];
            self.bands[band] = sample;
        }
        let white = self.white();
        [white, ((self.sum + white) * 0.2).clamp(-1., 1.)]
    }
}

#[derive(Clone, Copy, Default)]
struct VoiceCv {
    pitch: f32,
    velocity: f32,
    active: bool,
}

impl VoiceCv {
    fn sample(&mut self, note: Option<Note>, changed: bool) -> [f32; 3] {
        let was_active = self.active;
        self.active = note.is_some();
        if let Some(note) = note {
            self.pitch = (f32::from(note.key) - 69.) / 12.;
            self.velocity = f32::from(note.velocity) / 127.;
        }
        // One low sample lets an envelope retrigger on adjacent notes.
        [
            self.pitch,
            f32::from(self.active && !(was_active && changed)),
            self.velocity,
        ]
    }

    fn release(&mut self, block: ProcessBlock<'_>) {
        for (output, value) in block.outputs.iter_mut().zip(self.sample(None, false)) {
            output.fill(value);
        }
    }
}

pub(crate) struct ClipPlayer {
    clip: Option<MidiClip>,
    cursor: usize,
    cycle: Option<u64>,
    voice: VoiceCv,
}

impl ClipPlayer {
    fn new(clip: Option<MidiClip>) -> Self {
        Self {
            clip,
            cursor: 0,
            cycle: None,
            voice: VoiceCv::default(),
        }
    }

    fn inherit(&mut self, old: &Self) {
        self.voice = old.voice;
        if self
            .clip
            .as_ref()
            .zip(old.clip.as_ref())
            .is_some_and(|(new, old)| new.part == old.part && Arc::ptr_eq(&new.song, &old.song))
        {
            self.cursor = old.cursor;
            self.cycle = old.cycle;
        }
    }

    fn process(&mut self, block: ProcessBlock<'_>, looping: bool) {
        let Some(clip) = &self.clip else {
            self.voice.release(block);
            return;
        };
        let micros_per_sample = 1_000_000. / f64::from(block.sample_rate);
        let duration = clip.song.duration;
        let events = &clip.part().events;
        for i in 0..BLOCK {
            let elapsed = ((block.transport_frame + i as u64) as f64 * micros_per_sample) as u64;
            let (note, changed) = if block.playing && (looping || elapsed < duration) {
                let cycle = elapsed / duration;
                let position = elapsed % duration;
                let old_cursor = self.cursor;
                let next_event = events
                    .get(self.cursor)
                    .is_some_and(|event| event.at <= position);
                let wrapped = self.cycle != Some(cycle);
                if wrapped || next_event {
                    self.cursor = events.partition_point(|event| event.at <= position);
                    self.cycle = Some(cycle);
                }
                let current = self
                    .cursor
                    .checked_sub(1)
                    .and_then(|index| events[index].note);
                (current, wrapped || self.cursor != old_cursor)
            } else {
                self.cursor = 0;
                self.cycle = None;
                (None, false)
            };
            for (port, value) in self.voice.sample(note, changed).into_iter().enumerate() {
                block.outputs[port][i] = value;
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct LivePlayer {
    pub feed: Option<Arc<LiveFeed>>,
    last: Option<(usize, u32)>,
    voice: VoiceCv,
}

impl LivePlayer {
    fn inherit(&mut self, old: &Self) {
        self.voice = old.voice;
        if self
            .feed
            .as_ref()
            .zip(old.feed.as_ref())
            .is_some_and(|(new, old)| Arc::ptr_eq(new, old))
        {
            self.last = old.last;
        }
    }

    fn process(&mut self, block: ProcessBlock<'_>, channel: usize) {
        let Some(feed) = &self.feed else {
            self.voice.release(block);
            return;
        };
        let (generation, note) = feed.read(channel);
        let changed = self.last.replace((channel, generation)) != Some((channel, generation));
        for i in 0..BLOCK {
            for (port, value) in self
                .voice
                .sample(note, changed && i == 0)
                .into_iter()
                .enumerate()
            {
                block.outputs[port][i] = value;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_repeats_and_preserves_the_tail_when_the_graph_changes() {
        let mut delay = Delay::new(8000.);
        assert_eq!(delay.next(1., 80., 0.5, 1.), 0.);
        for _ in 1..80 {
            assert_eq!(delay.next(0., 80., 0.5, 1.), 0.);
        }
        assert_eq!(delay.next(0., 80., 0.5, 1.), 1.);

        let mut old = Processor::Delay(delay);
        let mut new = Processor::Delay(Delay::new(8000.));
        new.inherit(&mut old);
        let Processor::Delay(mut delay) = new else {
            unreachable!()
        };
        for _ in 81..160 {
            assert_eq!(delay.next(0., 80., 0.5, 1.), 0.);
        }
        assert_eq!(delay.next(0., 80., 0.5, 1.), 0.5);
    }

    #[test]
    fn pink_noise_has_more_adjacent_sample_correlation_than_white() {
        let mut noise = Noise::new(11);
        let mut previous = noise.next();
        let mut energy = [0., 0.];
        let mut difference = [0., 0.];
        for _ in 0..8192 {
            let sample = noise.next();
            for output in 0..2 {
                assert!((-1. ..=1.).contains(&sample[output]));
                energy[output] += sample[output].powi(2);
                difference[output] += (sample[output] - previous[output]).powi(2);
            }
            previous = sample;
        }
        assert!(difference[1] / energy[1] < 0.6 * difference[0] / energy[0]);
    }
}
