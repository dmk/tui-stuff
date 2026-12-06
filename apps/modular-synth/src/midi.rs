//! Imported MIDI clips and the shared monophonic note policy.
mod input;

pub use input::{devices, MidiDevice};
pub(crate) use input::{LiveFeed, LiveInputs};

use midly::{Format, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, sync::Arc};

const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_DURATION: u64 = 24 * 60 * 60 * 1_000_000;
const MAX_EVENTS: usize = 100_000;
const MAX_PARTS: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MidiSource {
    File(MidiClip),
    Device(MidiDevice),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiClip {
    pub(crate) song: Arc<Song>,
    pub(crate) part: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Song {
    pub name: String,
    pub duration: u64, // microseconds, shared by all parts in the file
    pub parts: Vec<Part>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Part {
    pub track: usize,
    pub channel: u8,
    pub name: String,
    pub events: Vec<NoteChange>,
}

impl Part {
    pub fn label(&self) -> String {
        let label = format!("Track {}  Ch {}", self.track + 1, self.channel + 1);
        if self.name.is_empty() {
            label
        } else {
            format!("{label}  {}", self.name)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub key: u8,
    pub velocity: u8,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoteChange {
    pub at: u64,
    pub note: Option<Note>,
}

impl MidiClip {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|error| format!("Cannot open MIDI file: {error}"))?;
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        Self::parse(&name, &bytes)
    }

    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err("MIDI file exceeds 4 MiB".into());
        }
        let smf = Smf::parse(bytes).map_err(|error| format!("Cannot read MIDI file: {error}"))?;
        if smf.header.format == Format::Sequential {
            return Err("Use a type 0 or type 1 MIDI file".into());
        }
        let timing = TimeMap::new(&smf)?;
        let mut parts = Vec::new();
        let mut duration = 0;
        let mut event_count = 0;
        for (track, events) in smf.tracks.iter().enumerate() {
            let mut voices: [Voice; 16] = std::array::from_fn(|_| Voice::default());
            let mut changes: [Vec<NoteChange>; 16] = Default::default();
            let mut name = String::new();
            for (tick, event) in timed(events) {
                let at = timing.micros(tick);
                duration = duration.max(at);
                match event {
                    TrackEventKind::Meta(MetaMessage::TrackName(text)) if name.is_empty() => {
                        name = clean_text(&String::from_utf8_lossy(text), 80);
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let channel = usize::from(channel.as_int());
                        if let Some(message) = NoteMessage::from_midi(message) {
                            if voices[channel].update(message) {
                                let note = voices[channel].current();
                                let changes = &mut changes[channel];
                                if let Some(last) = changes.last_mut().filter(|last| last.at == at)
                                {
                                    last.note = note;
                                } else {
                                    changes.push(NoteChange { at, note });
                                    event_count += 1;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            for (channel, events) in changes.into_iter().enumerate() {
                if events.iter().any(|event| event.note.is_some()) {
                    parts.push(Part {
                        track,
                        channel: channel as u8,
                        name: name.clone(),
                        events,
                    });
                }
            }
            if event_count > MAX_EVENTS || parts.len() > MAX_PARTS || duration > MAX_DURATION {
                return Err("MIDI file exceeds the playback limits".into());
            }
        }
        if parts.is_empty() || duration == 0 {
            return Err("MIDI file has no playable notes".into());
        }
        Ok(Self {
            song: Arc::new(Song {
                name: clean_text(name, 128),
                duration,
                parts,
            }),
            part: 0,
        })
    }

    pub(crate) fn part(&self) -> &Part {
        &self.song.parts[self.part]
    }

    pub(crate) fn valid(&self) -> bool {
        let song = &self.song;
        self.part < song.parts.len()
            && song.parts.len() <= MAX_PARTS
            && (1..=MAX_DURATION).contains(&song.duration)
            && text_valid(&song.name, 128)
            && song
                .parts
                .iter()
                .map(|part| part.events.len())
                .sum::<usize>()
                <= MAX_EVENTS
            && song.parts.iter().all(|part| {
                part.track < u16::MAX as usize
                    && part.channel < 16
                    && text_valid(&part.name, 80)
                    && part.events.iter().any(|event| event.note.is_some())
                    && part
                        .events
                        .windows(2)
                        .all(|events| events[0].at < events[1].at)
                    && part.events.iter().all(|event| {
                        event.at <= song.duration
                            && event.note.is_none_or(|note| {
                                note.key < 128 && (1..=127).contains(&note.velocity)
                            })
                    })
            })
    }
}

fn timed<'track, 'data: 'track>(
    events: &'track [TrackEvent<'data>],
) -> impl Iterator<Item = (u64, TrackEventKind<'data>)> + 'track {
    events.iter().scan(0_u64, |tick, event| {
        *tick += u64::from(event.delta.as_int());
        Some((*tick, event.kind))
    })
}

struct Tempo {
    tick: u64,
    elapsed: u128, // numerator in microseconds times ticks per beat
    per_beat: u32,
}

enum TimeMap {
    Beats(u16, Vec<Tempo>),
    Timecode(f64),
}

impl TimeMap {
    fn new(smf: &Smf<'_>) -> Result<Self, String> {
        match smf.header.timing {
            Timing::Metrical(ticks) if ticks.as_int() > 0 => {
                let mut changes: Vec<_> = smf
                    .tracks
                    .iter()
                    .flat_map(|track| {
                        timed(track).filter_map(|(tick, event)| {
                            if let TrackEventKind::Meta(MetaMessage::Tempo(tempo)) = event {
                                Some((tick, tempo.as_int().max(1)))
                            } else {
                                None
                            }
                        })
                    })
                    .collect();
                changes.sort_by_key(|&(tick, _)| tick);
                let mut map = vec![Tempo {
                    tick: 0,
                    elapsed: 0,
                    per_beat: 500_000,
                }];
                for (tick, per_beat) in changes {
                    let last = map.last().unwrap();
                    let elapsed =
                        last.elapsed + u128::from(tick - last.tick) * u128::from(last.per_beat);
                    map.push(Tempo {
                        tick,
                        elapsed,
                        per_beat,
                    });
                }
                Ok(Self::Beats(ticks.as_int(), map))
            }
            Timing::Timecode(fps, ticks) if ticks > 0 => Ok(Self::Timecode(
                1_000_000. / (f64::from(fps.as_f32()) * f64::from(ticks)),
            )),
            _ => Err("MIDI file has an invalid time division".into()),
        }
    }

    fn micros(&self, tick: u64) -> u64 {
        match self {
            Self::Beats(ticks, map) => {
                let tempo = &map[map.partition_point(|tempo| tempo.tick <= tick) - 1];
                let elapsed =
                    tempo.elapsed + u128::from(tick - tempo.tick) * u128::from(tempo.per_beat);
                (elapsed / u128::from(*ticks)).min(u128::from(u64::MAX)) as u64
            }
            Self::Timecode(scale) => (tick as f64 * scale).round() as u64,
        }
    }
}

fn clean_text(text: &str, max: usize) -> String {
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(max)
        .collect()
}

fn text_valid(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}

#[derive(Clone, Copy)]
enum NoteMessage {
    On(Note),
    Off(u8),
    Sustain(bool),
    Clear,
}

impl NoteMessage {
    fn from_midi(message: MidiMessage) -> Option<Self> {
        match message {
            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => Some(Self::On(Note {
                key: key.as_int(),
                velocity: vel.as_int(),
            })),
            MidiMessage::NoteOff { key, .. } | MidiMessage::NoteOn { key, .. } => {
                Some(Self::Off(key.as_int()))
            }
            MidiMessage::Controller { controller, value } => match controller.as_int() {
                64 => Some(Self::Sustain(value.as_int() >= 64)),
                120 | 123 => Some(Self::Clear),
                _ => None,
            },
            _ => None,
        }
    }
}

struct HeldNote {
    note: Note,
    pressed: bool,
}

struct Voice {
    held: Vec<HeldNote>,
    sustain: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            held: Vec::with_capacity(128),
            sustain: false,
        }
    }
}

impl Voice {
    fn current(&self) -> Option<Note> {
        self.held.last().map(|held| held.note)
    }

    fn update(&mut self, message: NoteMessage) -> bool {
        let before = self.current();
        match message {
            NoteMessage::On(note) => {
                self.held.retain(|held| held.note.key != note.key);
                self.held.push(HeldNote {
                    note,
                    pressed: true,
                });
            }
            NoteMessage::Off(key) if self.sustain => {
                if let Some(held) = self.held.iter_mut().find(|held| held.note.key == key) {
                    held.pressed = false;
                }
            }
            NoteMessage::Off(key) => self.held.retain(|held| held.note.key != key),
            NoteMessage::Sustain(sustain) => {
                self.sustain = sustain;
                if !sustain {
                    self.held.retain(|held| held.pressed);
                }
            }
            NoteMessage::Clear => self.held.clear(),
        }
        matches!(message, NoteMessage::On(_)) || before != self.current()
    }
}
