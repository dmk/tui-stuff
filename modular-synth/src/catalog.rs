use crate::model::*;

const fn linear(min: f32, max: f32) -> ParamScale {
    ParamScale::Linear { min, max }
}
const fn log(min: f32, max: f32) -> ParamScale {
    ParamScale::Logarithmic { min, max }
}
const fn p(name: &'static str, unit: &'static str, default: f32, scale: ParamScale) -> ParamSpec {
    ParamSpec {
        name,
        unit,
        default,
        scale,
        quantum: 0.,
    }
}
const fn note(name: &'static str, default: f32) -> ParamSpec {
    ParamSpec {
        quantum: 1. / 24.,
        ..p(name, "st", default, linear(0., 24.))
    }
}
const fn input(name: &'static str, signal: SignalKind, normal: f32) -> PortSpec {
    PortSpec {
        name,
        direction: PortDirection::Input,
        signal,
        normal,
        mixes: false,
    }
}
const fn output(name: &'static str, signal: SignalKind) -> PortSpec {
    PortSpec {
        name,
        direction: PortDirection::Output,
        signal,
        normal: 0.,
        mixes: false,
    }
}
const fn knob(x: i32, y: i32, id: u8) -> ControlPlacement {
    ControlPlacement {
        x,
        y,
        kind: ControlKind::Knob(ParamId(id)),
    }
}
const fn port(x: i32, y: i32, id: u8) -> ControlPlacement {
    ControlPlacement {
        x,
        y,
        kind: ControlKind::Port(PortId(id)),
    }
}
const fn control(x: i32, y: i32, kind: ControlKind) -> ControlPlacement {
    ControlPlacement { x, y, kind }
}
const WAVES: &[&str] = &["sine", "saw", "square", "triangle"];

static OSCILLATOR: ModuleSpec = ModuleSpec {
    name: "OSCILLATOR",
    subtitle: "voltage controlled",
    width: 24,
    accent: (193, 173, 136),
    parameters: &[
        p("Frequency", "Hz", 0.37, log(20., 2000.)),
        p("Fine", "st", 0.5, ParamScale::Bipolar { extent: 12. }),
        p(
            "Waveform",
            "",
            1. / 3.,
            ParamScale::Stepped { labels: WAVES },
        ),
    ],
    ports: &[
        input("V/OCT", SignalKind::Control, 0.),
        input("FM", SignalKind::Control, 0.),
        output("OUT", SignalKind::Audio),
    ],
    controls: &[
        knob(2, 4, 0),
        knob(13, 4, 1),
        control(7, 12, ControlKind::Switch(ParamId(2))),
        port(1, 19, 0),
        port(9, 19, 1),
        port(17, 19, 2),
    ],
};
static FILTER: ModuleSpec = ModuleSpec {
    name: "FILTER",
    subtitle: "resonant low pass",
    width: 24,
    accent: (126, 173, 153),
    parameters: &[
        p("Cutoff", "Hz", 0.59, log(30., 16000.)),
        p("Resonance", "%", 0.25, linear(0., 95.)),
        p("Drive", "×", 0.08, linear(1., 4.)),
        p("CV amount", "oct", 0.7, ParamScale::Bipolar { extent: 4. }),
    ],
    ports: &[
        input("IN", SignalKind::Audio, 0.),
        input("CUTOFF", SignalKind::Control, 0.),
        output("OUT", SignalKind::Audio),
    ],
    controls: &[
        knob(2, 4, 0),
        knob(13, 4, 1),
        knob(2, 11, 2),
        knob(13, 11, 3),
        port(1, 19, 0),
        port(9, 19, 1),
        port(17, 19, 2),
    ],
};
static AMPLIFIER: ModuleSpec = ModuleSpec {
    name: "AMPLIFIER",
    subtitle: "voltage controlled",
    width: 20,
    accent: (157, 151, 192),
    parameters: &[
        p("Level", "%", 0.7, linear(0., 100.)),
        p("CV amount", "%", 1., linear(0., 100.)),
    ],
    ports: &[
        input("IN", SignalKind::Audio, 0.),
        input("CV", SignalKind::Control, 1.),
        output("OUT", SignalKind::Audio),
    ],
    controls: &[
        control(2, 5, ControlKind::Slider(ParamId(0))),
        knob(10, 5, 1),
        port(0, 19, 0),
        port(6, 19, 1),
        port(12, 19, 2),
    ],
};
static ENVELOPE: ModuleSpec = ModuleSpec {
    name: "ENVELOPE",
    subtitle: "ADSR generator",
    width: 26,
    accent: (195, 151, 128),
    parameters: &[
        p("Attack", "s", 0.22, log(0.002, 3.)),
        p("Decay", "s", 0.42, log(0.005, 4.)),
        p("Sustain", "%", 0.4, linear(0., 100.)),
        p("Release", "s", 0.38, log(0.005, 5.)),
    ],
    ports: &[
        input("GATE", SignalKind::Gate, 0.),
        output("ENV", SignalKind::Control),
    ],
    controls: &[
        knob(3, 4, 0),
        knob(14, 4, 1),
        knob(3, 11, 2),
        knob(14, 11, 3),
        port(3, 19, 0),
        port(16, 19, 1),
    ],
};
static LFO: ModuleSpec = ModuleSpec {
    name: "LFO",
    subtitle: "slow modulation",
    width: 22,
    accent: (132, 162, 189),
    parameters: &[
        p("Rate", "Hz", 0.37, log(0.025, 20.)),
        p("Depth", "%", 0.75, linear(0., 100.)),
        p("Waveform", "", 0., ParamScale::Stepped { labels: WAVES }),
    ],
    ports: &[
        input("RESET", SignalKind::Trigger, 0.),
        output("OUT", SignalKind::Control),
    ],
    controls: &[
        knob(1, 4, 0),
        knob(12, 4, 1),
        control(6, 12, ControlKind::Switch(ParamId(2))),
        port(2, 19, 0),
        port(13, 19, 1),
    ],
};
static SEQUENCER: ModuleSpec = ModuleSpec {
    name: "SEQUENCER",
    subtitle: "sixteen steps",
    width: 40,
    accent: (188, 170, 114),
    parameters: &[
        p("Tempo", "BPM", 0.4, linear(40., 240.)),
        p("Gate length", "%", 0.55, linear(5., 95.)),
        note("Step 01", 0.),
        note("Step 02", 0. / 24.),
        note("Step 03", 7. / 24.),
        note("Step 04", 0.),
        note("Step 05", 12. / 24.),
        note("Step 06", 7. / 24.),
        note("Step 07", 3. / 24.),
        note("Step 08", 7. / 24.),
        note("Step 09", 0.),
        note("Step 10", 0.),
        note("Step 11", 10. / 24.),
        note("Step 12", 7. / 24.),
        note("Step 13", 12. / 24.),
        note("Step 14", 15. / 24.),
        note("Step 15", 7. / 24.),
        note("Step 16", 3. / 24.),
    ],
    ports: &[
        output("PITCH", SignalKind::Control),
        output("GATE", SignalKind::Gate),
        input("CLOCK", SignalKind::Gate, 0.),
    ],
    controls: &[
        knob(3, 4, 0),
        knob(16, 4, 1),
        control(30, 5, ControlKind::Button(ButtonKind::Run)),
        control(4, 11, ControlKind::Steps),
        port(5, 20, 0),
        port(27, 20, 1),
        port(16, 20, 2),
    ],
};
static OUTPUT: ModuleSpec = ModuleSpec {
    name: "OUTPUT",
    subtitle: "master / spectrum",
    width: 22,
    accent: (172, 181, 180),
    parameters: &[p("Volume", "%", 0.3, linear(0., 100.))],
    ports: &[PortSpec {
        mixes: true,
        ..input("IN", SignalKind::Audio, 0.)
    }],
    controls: &[
        knob(2, 4, 0),
        control(13, 4, ControlKind::Meter),
        control(3, 12, ControlKind::Button(ButtonKind::Mute)),
        port(2, 19, 0),
    ],
};

static OSCILLOGRAPH: ModuleSpec = ModuleSpec {
    name: "OSCILLOGRAPH",
    subtitle: "input waveform",
    width: 64,
    accent: (113, 210, 174),
    parameters: &[
        p("Window", "ms", 0.5, log(2., 20.)),
        p("Gain", "×", 0.5, log(0.125, 8.)),
        p("Trigger", "", 0.5, ParamScale::Bipolar { extent: 1. }),
        p(
            "Sweep",
            "",
            0.,
            ParamScale::Stepped {
                labels: &["rising", "falling", "free"],
            },
        ),
    ],
    ports: &[
        input("IN", SignalKind::Audio, 0.),
        output("OUT", SignalKind::Audio),
    ],
    controls: &[
        knob(2, 16, 0),
        knob(13, 16, 1),
        knob(24, 16, 2),
        knob(35, 16, 3),
        port(46, 19, 0),
        port(55, 19, 1),
    ],
};

const NOTE_OUTPUTS: &[PortSpec] = &[
    output("PITCH", SignalKind::Control),
    output("GATE", SignalKind::Gate),
    output("VELOCITY", SignalKind::Control),
];

static MIDI_FILE: ModuleSpec = ModuleSpec {
    name: "MIDI FILE PLAYER",
    subtitle: "imported note sequences",
    width: 40,
    accent: (151, 189, 217),
    parameters: &[p("LOOP", "", 1., linear(0., 1.))],
    ports: NOTE_OUTPUTS,
    controls: &[
        control(2, 14, ControlKind::Button(ButtonKind::LoadMidi)),
        control(14, 14, ControlKind::Button(ButtonKind::MidiPart)),
        control(26, 14, ControlKind::Button(ButtonKind::Toggle(ParamId(0)))),
        port(2, 19, 0),
        port(14, 19, 1),
        port(26, 19, 2),
    ],
};

static DELAY: ModuleSpec = ModuleSpec {
    name: "DELAY",
    subtitle: "echo with feedback",
    width: 34,
    accent: (169, 146, 193),
    parameters: &[
        p("Time", "ms", 0.54, log(10., 2000.)),
        p("Feedback", "%", 0.37, linear(0., 95.)),
        p("Mix", "%", 0.35, linear(0., 100.)),
    ],
    ports: &[
        input("IN", SignalKind::Audio, 0.),
        output("OUT", SignalKind::Audio),
    ],
    controls: &[
        knob(2, 5, 0),
        knob(12, 5, 1),
        knob(22, 5, 2),
        port(2, 19, 0),
        port(24, 19, 1),
    ],
};

static CLOCK: ModuleSpec = ModuleSpec {
    name: "CLOCK / DIVIDER",
    subtitle: "quarter, eighth, and sixteenth notes",
    width: 30,
    accent: (193, 174, 125),
    parameters: &[p("Tempo", "BPM", 1. / 3., linear(30., 300.))],
    ports: &[
        output("1/4", SignalKind::Trigger),
        output("1/8", SignalKind::Trigger),
        output("1/16", SignalKind::Trigger),
    ],
    controls: &[
        knob(2, 5, 0),
        port(2, 19, 0),
        port(11, 19, 1),
        port(20, 19, 2),
    ],
};

static NOISE: ModuleSpec = ModuleSpec {
    name: "NOISE GENERATOR",
    subtitle: "white and pink noise",
    width: 24,
    accent: (167, 180, 149),
    parameters: &[p("Level", "%", 0.6, linear(0., 100.))],
    ports: &[
        output("WHITE", SignalKind::Audio),
        output("PINK", SignalKind::Audio),
    ],
    controls: &[knob(2, 5, 0), port(2, 19, 0), port(13, 19, 1)],
};

static MIDI_IN: ModuleSpec = ModuleSpec {
    name: "LIVE MIDI IN",
    subtitle: "keyboard and controller input",
    width: 34,
    accent: (139, 191, 169),
    parameters: &[ParamSpec {
        quantum: 1. / 15.,
        ..p("Channel", "", 0., ParamScale::Integer { min: 1, max: 16 })
    }],
    ports: NOTE_OUTPUTS,
    controls: &[
        control(2, 6, ControlKind::Button(ButtonKind::MidiDevice)),
        knob(15, 5, 0),
        port(2, 19, 0),
        port(12, 19, 1),
        port(22, 19, 2),
    ],
};

pub fn spec(kind: ModuleKind) -> &'static ModuleSpec {
    match kind {
        ModuleKind::Oscillator => &OSCILLATOR,
        ModuleKind::Filter => &FILTER,
        ModuleKind::Amplifier => &AMPLIFIER,
        ModuleKind::Envelope => &ENVELOPE,
        ModuleKind::Lfo => &LFO,
        ModuleKind::Sequencer => &SEQUENCER,
        ModuleKind::Output => &OUTPUT,
        ModuleKind::Oscillograph => &OSCILLOGRAPH,
        ModuleKind::MidiFile => &MIDI_FILE,
        ModuleKind::Delay => &DELAY,
        ModuleKind::Clock => &CLOCK,
        ModuleKind::Noise => &NOISE,
        ModuleKind::MidiIn => &MIDI_IN,
    }
}
macro_rules! definitions {
    ($($name:ident),*) => { $(pub struct $name;
        impl ModuleDefinition for $name { const KIND: ModuleKind = ModuleKind::$name; })* };
}
definitions!(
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
    MidiIn
);
