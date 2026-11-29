//! MIDI device discovery and bounded handoff from the MIDI thread to audio.
use super::{clean_text, text_valid, Note, NoteMessage, Voice};
use crate::model::Patch;
use midir::{Ignore, MidiInput, MidiInputConnection, MidiInputPort};
use midly::live::LiveEvent;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MidiDevice {
    pub id: String,
    pub name: String,
}

impl MidiDevice {
    pub(crate) fn valid(&self) -> bool {
        !self.id.is_empty() && text_valid(&self.id, 512) && text_valid(&self.name, 128)
    }
}

fn input_ports() -> Result<Vec<(MidiDevice, MidiInputPort)>, String> {
    let input = MidiInput::new("Modular Synth").map_err(|error| error.to_string())?;
    Ok(input
        .ports()
        .into_iter()
        .filter_map(|port| {
            let name = clean_text(&input.port_name(&port).ok()?, 128);
            let device = MidiDevice {
                id: port.id(),
                name,
            };
            device.valid().then_some((device, port))
        })
        .collect())
}

pub fn devices() -> Result<Vec<MidiDevice>, String> {
    input_ports().map(|ports| ports.into_iter().map(|(device, _)| device).collect())
}

#[derive(Default)]
pub(crate) struct LiveFeed([AtomicU32; 16]);

impl LiveFeed {
    pub fn read(&self, channel: usize) -> (u32, Option<Note>) {
        let value = self.0[channel].load(Ordering::Acquire);
        let velocity = (value & 127) as u8;
        let key = ((value >> 7) & 127) as u8;
        (value, (velocity != 0).then_some(Note { key, velocity }))
    }

    fn set(&self, channel: usize, note: Option<Note>) {
        let value = &self.0[channel];
        let generation = (value.load(Ordering::Relaxed) & !0x3fff).wrapping_add(1 << 14);
        let bits = note.map_or(0, |note| {
            u32::from(note.key) << 7 | u32::from(note.velocity)
        });
        value.store(generation | bits, Ordering::Release);
    }

    fn clear(&self) {
        for channel in 0..16 {
            self.set(channel, None);
        }
    }
}

#[derive(Default)]
struct InputState {
    feed: Arc<LiveFeed>,
    channels: [Voice; 16],
}

impl InputState {
    fn receive(&mut self, bytes: &[u8]) {
        let Ok(LiveEvent::Midi { channel, message }) = LiveEvent::parse(bytes) else {
            return;
        };
        let Some(message) = NoteMessage::from_midi(message) else {
            return;
        };
        let channel = usize::from(channel.as_int());
        let voice = &mut self.channels[channel];
        if voice.update(message) {
            self.feed.set(channel, voice.current());
        }
    }
}

#[derive(Default)]
struct OpenInput {
    feed: Arc<LiveFeed>,
    connection: Option<(String, MidiInputConnection<InputState>)>,
}

#[derive(Default)]
pub(crate) struct LiveInputs(HashMap<MidiDevice, OpenInput>);

impl LiveInputs {
    pub fn configure(&mut self, patch: &Patch) {
        let wanted: HashSet<_> = patch
            .modules
            .iter()
            .filter_map(|module| {
                if let Some(super::MidiSource::Device(device)) = &module.midi {
                    Some(device)
                } else {
                    None
                }
            })
            .collect();
        self.0.retain(|device, input| {
            if wanted.contains(device) {
                true
            } else {
                input.connection = None;
                input.feed.clear();
                false
            }
        });
        for device in wanted {
            self.0.entry(device.clone()).or_default();
        }
        self.poll();
    }

    pub fn feed(&self, device: &MidiDevice) -> Option<Arc<LiveFeed>> {
        Some(Arc::clone(&self.0.get(device)?.feed))
    }

    pub fn poll(&mut self) {
        if self.0.is_empty() {
            return;
        }
        let ports = input_ports().unwrap_or_default();
        for (wanted, input) in &mut self.0 {
            let endpoint = ports
                .iter()
                .find(|(device, _)| device == wanted)
                .or_else(|| {
                    // Some backends assign a new port ID after unplugging a controller.
                    let mut names = ports
                        .iter()
                        .filter(|(device, _)| device.name == wanted.name);
                    let first = names.next();
                    if names.next().is_none() {
                        first
                    } else {
                        None
                    }
                });
            if input.connection.as_ref().map(|(id, _)| id) == endpoint.map(|(device, _)| &device.id)
            {
                continue;
            }
            input.connection = None;
            input.feed.clear();
            if let Some((device, port)) = endpoint {
                if let Ok(mut midi) = MidiInput::new("Modular Synth") {
                    midi.ignore(Ignore::All);
                    let state = InputState {
                        feed: Arc::clone(&input.feed),
                        ..InputState::default()
                    };
                    if let Ok(connection) = midi.connect(
                        port,
                        "Modular Synth",
                        |_, bytes, state| {
                            state.receive(bytes);
                        },
                        state,
                    ) {
                        input.connection = Some((device.id.clone(), connection));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_input_tracks_channels_velocity_and_sustain() {
        let mut input = InputState::default();
        input.receive(&[0x91, 69, 80]);
        assert_eq!(input.feed.read(0).1, None);
        assert_eq!(
            input.feed.read(1).1,
            Some(Note {
                key: 69,
                velocity: 80
            })
        );
        input.receive(&[0xb1, 64, 127]);
        input.receive(&[0x91, 69, 0]);
        assert!(input.feed.read(1).1.is_some());
        input.receive(&[0xb1, 64, 0]);
        assert_eq!(input.feed.read(1).1, None);
    }
}
