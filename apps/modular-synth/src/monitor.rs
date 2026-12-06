//! Publish complete signal windows. Analysis runs on the drawing thread.
use crate::audio::BLOCK;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};

const WINDOW: usize = 2048;
const BUFFERS: usize = 3;
pub const BANDS: usize = 8;

pub struct MonitorFeed {
    sequence: AtomicUsize,
    rate: AtomicU32,
    frames: [[AtomicU32; WINDOW]; BUFFERS],
}
impl Default for MonitorFeed {
    fn default() -> Self {
        Self {
            sequence: AtomicUsize::new(0),
            rate: AtomicU32::new(48000_f32.to_bits()),
            frames: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU32::new(0))),
        }
    }
}

#[derive(Default)]
pub struct Capture {
    pos: usize,
}
impl Capture {
    pub fn push(&mut self, block: &[f32; BLOCK], rate: f32, feed: &MonitorFeed) {
        // Keep enough history for the trigger and the longest sweep on high-rate devices.
        let stride = ((rate / 64000.).ceil() as usize)
            .clamp(1, BLOCK)
            .next_power_of_two();
        let next = feed.sequence.load(SeqCst).wrapping_add(1);
        let frame = &feed.frames[next % BUFFERS];
        for chunk in block.chunks_exact(stride) {
            let sample = if stride == 1 {
                chunk[0]
            } else {
                chunk.iter().sum::<f32>() / stride as f32
            };
            frame[self.pos].store(sample.to_bits(), SeqCst);
            self.pos += 1;
        }
        if self.pos == WINDOW {
            feed.rate.store((rate / stride as f32).to_bits(), SeqCst);
            feed.sequence.store(next, SeqCst);
            self.pos = 0;
        }
    }
}

pub struct Waveform {
    rate: f32,
    previous: Option<[f32; WINDOW]>,
    latest: [f32; WINDOW],
}

impl MonitorFeed {
    pub fn snapshot(&self) -> Option<Waveform> {
        let seq = self.sequence.load(SeqCst);
        if seq == 0 {
            return None;
        }
        // Read both completed blocks so a crossing near a boundary can still
        // use the beginning of the next block to complete its sweep.
        let previous = (seq > 1).then(|| self.read_frame(seq - 1));
        let latest = self.read_frame(seq);
        let rate = f32::from_bits(self.rate.load(SeqCst));
        (self.sequence.load(SeqCst) == seq).then_some(Waveform {
            rate,
            previous,
            latest,
        })
    }

    fn read_frame(&self, seq: usize) -> [f32; WINDOW] {
        std::array::from_fn(|i| f32::from_bits(self.frames[seq % BUFFERS][i].load(SeqCst)))
    }
}

#[derive(Default)]
pub struct Display {
    sequence: usize,
    pub bands: [f32; BANDS],
}
impl Display {
    pub fn update(&mut self, feed: &MonitorFeed) {
        let seq = feed.sequence.load(SeqCst);
        if seq == 0 || seq == self.sequence {
            return;
        }
        let samples = feed.read_frame(seq);
        let rate = f32::from_bits(feed.rate.load(SeqCst));
        if feed.sequence.load(SeqCst) != seq {
            return;
        }
        let elapsed = seq.wrapping_sub(self.sequence) as f32 * WINDOW as f32 / rate;
        self.sequence = seq;
        // Octave-wide constant-Q bandpass filters, centered at 62.5 Hz through 8 kHz.
        for (i, level) in self.bands.iter_mut().enumerate() {
            let frequency = 62.5 * (1 << i) as f32;
            let mut energy = 0.;
            if frequency < rate * 0.5 {
                let omega = std::f32::consts::TAU * frequency / rate;
                let alpha = omega.sin() / (2. * 2_f32.sqrt());
                let gain = alpha / (1. + alpha);
                let a1 = -2. * omega.cos() / (1. + alpha);
                let a2 = (1. - alpha) / (1. + alpha);
                let (mut z1, mut z2) = (0., 0.);
                for (n, &x) in samples.iter().enumerate() {
                    let y = gain * x + z1;
                    z1 = z2 - a1 * y;
                    z2 = -gain * x - a2 * y;
                    if n >= WINDOW / 2 {
                        energy += y * y;
                    }
                }
            }
            let db = 10. * (energy / (WINDOW / 2) as f32).max(1e-10).log10();
            let target = ((db + 54.) / 54.).clamp(0., 1.);
            let response = if target > *level { 0.045 } else { 0.25 };
            *level += (target - *level) * (1. - (-elapsed / response).exp());
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sweep {
    Rising,
    Falling,
    Free,
}

impl Waveform {
    pub fn trace(
        &self,
        ms: f32,
        threshold: f32,
        sweep: Sweep,
    ) -> Option<impl Iterator<Item = f32> + '_> {
        let length = (self.rate * ms / 1000.).round().clamp(2., WINDOW as f32) as usize;
        let last = WINDOW * 2 - length;
        let start = if sweep == Sweep::Free {
            (last, 0.)
        } else {
            // Look only where there are enough following samples to draw the sweep.
            let first = if self.previous.is_some() {
                WINDOW - length
            } else {
                WINDOW
            };
            (first..last).rev().find_map(|i| {
                let before = self.sample(i);
                let after = self.sample(i + 1);
                let crosses = match sweep {
                    Sweep::Rising => before <= threshold && after > threshold,
                    Sweep::Falling => before >= threshold && after < threshold,
                    Sweep::Free => false,
                };
                crosses.then(|| (i, (threshold - before) / (after - before)))
            })?
        };
        let (start, fraction) = start;
        Some((start..start + length).map(move |i| {
            let sample = self.sample(i);
            if fraction == 0. {
                sample
            } else {
                sample + fraction * (self.sample(i + 1) - sample)
            }
        }))
    }

    fn sample(&self, index: usize) -> f32 {
        if index < WINDOW {
            self.previous.as_ref().unwrap()[index]
        } else {
            self.latest[index - WINDOW]
        }
    }
}

#[derive(Default)]
pub struct ScopeDisplay {
    pub samples: Vec<f32>,
    pub status: &'static str,
}
impl ScopeDisplay {
    pub fn update(&mut self, feed: &MonitorFeed, ms: f32, threshold: f32, sweep: Sweep) {
        let Some(waveform) = feed.snapshot() else {
            return;
        };
        let trace = waveform.trace(ms, threshold, sweep);
        if let Some(samples) = trace {
            self.samples.clear();
            self.samples.extend(samples);
            self.status = if sweep == Sweep::Free {
                "FREE"
            } else {
                "TRIGGERED"
            };
        } else {
            self.status = if self.samples.is_empty() {
                "WAITING FOR TRIGGER"
            } else {
                "HOLDING LAST TRACE"
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_light_their_octave_and_lock_the_trace_across_frames() {
        for (rate, band) in [(44100., 0), (48000., 4), (192000., 7)] {
            let feed = MonitorFeed::default();
            let mut capture = Capture::default();
            let mut display = Display::default();
            let frequency = 62.5 * (1 << band) as f32;
            let mut frames = 0;
            for block in 0..512 {
                let samples = std::array::from_fn(|i| {
                    (std::f32::consts::TAU * frequency * (block * BLOCK + i) as f32 / rate + 0.8)
                        .sin()
                });
                capture.push(&samples, rate, &feed);
                let previous = display.sequence;
                display.update(&feed);
                if display.sequence != previous {
                    frames += 1;
                    let waveform = feed.snapshot().unwrap();
                    let trace: Vec<_> = waveform.trace(20., 0., Sweep::Rising).unwrap().collect();
                    assert_eq!(trace.len(), (0.02 * waveform.rate).round() as usize);
                    assert!(trace[0].abs() < 1e-6);
                    assert!(trace[1] > trace[0]);
                    assert_eq!(
                        display
                            .bands
                            .iter()
                            .enumerate()
                            .max_by(|a, b| a.1.total_cmp(b.1))
                            .unwrap()
                            .0,
                        band
                    );
                }
            }
            assert!(frames > 1);
            let level = display.bands[band];
            for _ in 0..256 {
                capture.push(&[0.; BLOCK], rate, &feed);
            }
            display.update(&feed);
            assert!(display.bands[band] > 0. && display.bands[band] < level);
            assert!(feed
                .snapshot()
                .unwrap()
                .trace(20., 0., Sweep::Rising)
                .is_none());
        }
    }
    #[test]
    fn triggered_scope_captures_across_a_boundary_and_holds_on_signal_loss() {
        let feed = MonitorFeed::default();
        let mut capture = Capture::default();
        let mut display = ScopeDisplay::default();
        // A single rising edge too late to fit the sweep in the first frame.
        for i in 0..WINDOW / BLOCK {
            let block = if i == WINDOW / BLOCK - 1 {
                std::array::from_fn(|j| if j < BLOCK - 8 { -0.5 } else { 0.5 })
            } else {
                [-0.5; BLOCK]
            };
            capture.push(&block, 48000., &feed);
        }
        display.update(&feed, 10., 0., Sweep::Rising);
        assert!(display.samples.is_empty());
        assert_eq!(display.status, "WAITING FOR TRIGGER");

        for _ in 0..WINDOW / BLOCK {
            capture.push(&[0.5; BLOCK], 48000., &feed);
        }
        display.update(&feed, 10., 0., Sweep::Rising);
        assert_eq!(display.status, "TRIGGERED");
        assert_eq!(display.samples.len(), 480);
        assert_eq!(display.samples[0], 0.);
        assert_eq!(display.samples[1], 0.5);
        let captured = display.samples.clone();

        for _ in 0..WINDOW / BLOCK {
            capture.push(&[0.; BLOCK], 48000., &feed);
        }
        display.update(&feed, 10., 0., Sweep::Rising);
        assert_eq!(display.status, "HOLDING LAST TRACE");
        assert_eq!(display.samples, captured);

        display.update(&feed, 10., 0., Sweep::Free);
        assert!(display.samples.iter().all(|&s| s == 0.));
        assert_eq!(display.status, "FREE");
    }
}
