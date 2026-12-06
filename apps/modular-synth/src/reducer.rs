use crate::{
    action::{Action, ControlEvent, ModuleEvent},
    midi::MidiSource,
    model::*,
    state::{AppState, Overlay},
};
use tui_dispatch::ReducerResult;

pub fn fits(patch: &Patch, ignore: Option<ModuleId>, kind: ModuleKind, x: i32, row: i32) -> bool {
    patch
        .modules
        .iter()
        .filter(|m| Some(m.id) != ignore && m.row == row)
        .all(|m| x + kind.spec().width as i32 <= m.x || x >= m.x + m.kind.spec().width as i32)
}
fn frame(s: &mut AppState, width: u16, height: u16, selected: bool) {
    let modules: Vec<_> = s
        .patch
        .modules
        .iter()
        .filter(|m| !selected || Some(m.id) == s.selected)
        .collect();
    if modules.is_empty() {
        return;
    }
    let left = modules.iter().map(|m| m.x).min().unwrap() as f32 - 4.;
    let top = modules.iter().map(|m| m.row * ROW_PITCH).min().unwrap() as f32 - 3.;
    let right = modules
        .iter()
        .map(|m| m.x + m.kind.spec().width as i32)
        .max()
        .unwrap() as f32
        + 4.;
    let bottom = modules
        .iter()
        .map(|m| m.row * ROW_PITCH + RACK_HEIGHT)
        .max()
        .unwrap() as f32
        + 4.;
    s.camera.zoom = (0..=5)
        .find(|z| {
            let mut c = s.camera;
            c.zoom = *z;
            (right - left) * c.scale() <= width as f32
                && (bottom - top) * c.scale() <= height as f32
        })
        .unwrap_or(5);
    if selected {
        s.camera.zoom = 0;
    }
    s.camera.x = (left + right) / 2. - width as f32 / s.camera.scale() / 2.;
    s.camera.y = (top + bottom) / 2. - height as f32 / s.camera.scale() / 2.;
}
fn navigate(s: &mut AppState, dx: i32, dy: i32) {
    let Some(m) = s.selected_module() else {
        s.selected = s.patch.modules.first().map(|m| m.id);
        return;
    };
    if let Some(index) = s.focused {
        let controls = m.kind.spec().controls;
        if let Some(current) = controls.get(index) {
            let candidate = controls
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != index)
                .filter_map(|(i, c)| {
                    let (x, y) = ((c.x - current.x) as f32, (c.y - current.y) as f32);
                    let along = x * dx as f32 + y * dy as f32;
                    (along > 0.).then_some((i, along + (x * dy as f32 - y * dx as f32).abs() * 3.))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = candidate {
                s.focused = Some(i);
            }
        }
    } else {
        let o = m.origin();
        let id = m.id;
        s.selected = s
            .patch
            .modules
            .iter()
            .filter(|m| m.id != id)
            .filter_map(|m| {
                let p = m.origin();
                let (x, y) = (p.x - o.x, p.y - o.y);
                let along = x * dx as f32 + y * dy as f32;
                (along > 0.).then_some((m.id, along + (x * dy as f32 - y * dx as f32).abs() * 2.))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
            .or(s.selected);
    }
}
pub fn reducer(s: &mut AppState, action: Action) -> ReducerResult {
    match action {
        Action::Module(id, ModuleEvent::Parameter(param, event)) => match event {
            ControlEvent::BeginEdit => s.begin(),
            ControlEvent::CommitEdit => s.commit(),
            ControlEvent::CancelEdit => {
                return reducer(s, Action::Cancel);
            }
            ControlEvent::SetNormalized(v) if v.is_finite() => {
                let automatic = s.gesture.is_none();
                s.begin();
                if let Some(value) = s
                    .patch
                    .module_mut(id)
                    .and_then(|m| m.values.get_mut(param.0 as usize))
                {
                    let v = v.clamp(0., 1.);
                    if *value != v {
                        *value = v;
                        s.changed(false);
                    }
                }
                if automatic {
                    s.commit();
                }
            }
            _ => {}
        },
        Action::Module(id, ModuleEvent::Port(port)) => {
            return reducer(s, Action::Patch(Endpoint { module: id, port }))
        }
        Action::Module(id, ModuleEvent::ToggleStep(step)) if step < 16 => {
            s.begin();
            if let Some(m) = s.patch.module_mut(id) {
                m.gates ^= 1 << step;
            }
            s.changed(false);
            s.commit();
        }
        Action::Module(id, ModuleEvent::MidiSource(source)) => {
            let Some(module) = s.patch.module(id) else {
                return ReducerResult::unchanged();
            };
            if !module.accepts_midi(source.as_ref()) {
                s.notice = "Invalid MIDI source for this module".into();
            } else {
                if module.midi != source {
                    s.begin();
                    s.patch.module_mut(id).unwrap().midi = source;
                    s.changed(true);
                    s.commit();
                }
                s.notice.clear();
                s.overlay = Overlay::None;
            }
        }
        Action::Module(..) => {}
        Action::Select(id) => {
            s.selected = id.filter(|id| s.patch.module(*id).is_some());
            s.focused = None;
        }
        Action::FocusControl(index) => {
            s.focused = index.filter(|i| {
                s.selected_module()
                    .is_some_and(|m| *i < m.kind.spec().controls.len())
            });
        }
        Action::StepFocus(i) => s.step_cursor = i.min(15),
        Action::Navigate(dx, dy) => navigate(s, dx, dy),
        Action::CycleModule(delta) => {
            if !s.patch.modules.is_empty() {
                let index = s
                    .selected
                    .and_then(|id| s.patch.modules.iter().position(|m| m.id == id))
                    .unwrap_or(0);
                let next = (index as isize + delta as isize)
                    .rem_euclid(s.patch.modules.len() as isize) as usize;
                let module = &s.patch.modules[next];
                s.selected = Some(module.id);
                s.focused = if s.pending_port.is_some() {
                    module
                        .kind
                        .spec()
                        .controls
                        .iter()
                        .position(|c| matches!(c.kind, ControlKind::Port(_)))
                } else {
                    None
                };
            }
        }
        Action::BeginGesture => s.begin(),
        Action::CommitGesture => s.commit(),
        Action::Move(id, x, row) => {
            let Some(m) = s.patch.module(id) else {
                return ReducerResult::unchanged();
            };
            let (x, row) = (x.clamp(-1_000_000, 1_000_000), row.clamp(-10_000, 10_000));
            if fits(&s.patch, Some(id), m.kind, x, row) {
                let automatic = s.gesture.is_none();
                s.begin();
                let m = s.patch.module_mut(id).unwrap();
                m.x = x;
                m.row = row;
                s.changed(false);
                if automatic {
                    s.commit();
                }
            }
        }
        Action::Add(kind, x, row) => {
            if x.abs_diff(0) > 1_000_000 || row.abs_diff(0) > 10_000 || s.next_id == u64::MAX {
                s.notice = "Rack coordinate or identity limit reached".into();
            } else if s.patch.modules.len() >= MAX_MODULES {
                s.notice = "Module limit reached (64)".into();
            } else if fits(&s.patch, None, kind, x, row) {
                s.begin();
                let slot = (0..MAX_MODULES)
                    .find(|i| s.patch.modules.iter().all(|m| m.slot as usize != *i))
                    .unwrap();
                let id = ModuleId(s.next_id);
                s.next_id += 1;
                s.patch
                    .modules
                    .push(Module::new(id, slot as u8, kind, x, row));
                s.selected = Some(id);
                s.focused = None;
                s.overlay = Overlay::None;
                s.changed(true);
                s.commit();
            } else {
                s.notice = "That rack position is occupied".into();
            }
        }
        Action::Duplicate => {
            if let Some(m) = s.selected_module().cloned() {
                let mut x = m.x + m.kind.spec().width as i32 + 2;
                while !fits(&s.patch, None, m.kind, x, m.row) {
                    x += 2;
                }
                reducer(s, Action::Add(m.kind, x, m.row));
                if s.selected != Some(m.id) {
                    let new = s.patch.module_mut(s.selected.unwrap()).unwrap();
                    new.values = m.values;
                    new.gates = m.gates;
                    new.midi = m.midi;
                }
            }
        }
        Action::Delete => {
            if let Some(id) = s.selected {
                s.begin();
                s.patch.modules.retain(|m| m.id != id);
                s.patch
                    .cables
                    .retain(|c| c.from.module != id && c.to.module != id);
                s.repair_focus();
                s.changed(true);
                s.commit();
            }
        }
        Action::Patch(endpoint) => {
            if s.patch.port(endpoint).is_none() {
                return ReducerResult::unchanged();
            }
            if let Some(start) = s.pending_port {
                if start == endpoint {
                    s.pending_port = None;
                    s.commit();
                } else {
                    s.begin();
                    match s.patch.connect(start, endpoint, s.next_cable) {
                        Ok(()) => {
                            s.next_cable += 1;
                            s.pending_port = None;
                            s.changed(true);
                            s.commit();
                        }
                        Err(error) => s.notice = error,
                    }
                }
            } else {
                s.pending_port = Some(endpoint);
            }
        }
        Action::EndPatch => {
            s.pending_port = None;
            s.commit();
        }
        Action::Disconnect(e) => {
            s.begin();
            s.patch.cables.retain(|c| c.from != e && c.to != e);
            s.changed(true);
            s.commit();
        }
        Action::DeleteCable(id) => {
            let automatic = s.gesture.is_none();
            s.begin();
            s.patch.cables.retain(|c| c.id != id);
            s.changed(true);
            if automatic {
                s.commit();
            }
        }
        Action::Pan(dx, dy) => {
            s.camera.x = (s.camera.x + dx).clamp(-1_000_000., 1_000_000.);
            s.camera.y = (s.camera.y + dy).clamp(-280_000., 280_000.);
        }
        Action::Zoom(delta, anchor) => {
            let before = s.camera.world(anchor);
            s.camera.zoom = (s.camera.zoom as i8 + delta).clamp(0, 5) as u8;
            s.camera.x = before.x - anchor.x / s.camera.scale();
            s.camera.y = before.y - anchor.y / s.camera.scale();
        }
        Action::Fit(w, h) => frame(s, w, h, false),
        Action::Frame(w, h) => frame(s, w, h, true),
        Action::Undo | Action::Redo => {
            s.commit();
            let redo = action == Action::Redo;
            let patch = if redo { s.redo.pop() } else { s.undo.pop() };
            if let Some(patch) = patch {
                let old = std::mem::replace(&mut s.patch, patch);
                if redo {
                    s.undo.push(old);
                } else {
                    s.redo.push(old);
                }
                s.pending_port = None;
                s.focused = None;
                s.repair_focus();
                s.changed(true);
            }
        }
        Action::Cancel => {
            if s.gesture.is_some() || s.pending_port.is_some() {
                if let Some(patch) = s.gesture.take() {
                    s.patch = patch;
                    s.changed(true);
                    s.repair_focus();
                }
                s.pending_port = None;
            } else if s.overlay != Overlay::None {
                s.overlay = Overlay::None;
            } else if s.focused.is_some() {
                s.focused = None;
            } else {
                s.overlay = Overlay::Menu;
                s.overlay_index = 0;
            }
        }
        Action::Menu => {
            s.overlay = Overlay::Menu;
            s.overlay_index = 0;
        }
        Action::Picker => {
            s.overlay = Overlay::Picker;
            s.query.clear();
            s.overlay_index = 0;
        }
        Action::Help => s.overlay = Overlay::Help,
        Action::CloseOverlay => s.overlay = Overlay::None,
        Action::OverlayIndex(i) => s.overlay_index = i,
        Action::Query(query) => {
            s.query = query;
            s.overlay_index = 0;
        }
        Action::ValueEditor => {
            if let Some((id, p, value)) = s.focused_parameter() {
                if let Some(m) = s.patch.module(id) {
                    s.value_text = format!(
                        "{:.4}",
                        m.kind.spec().parameters[p.0 as usize].scale.physical(value)
                    );
                    s.overlay = Overlay::Value;
                }
            }
        }
        Action::ValueText(text) => s.value_text = text,
        Action::MidiFileDialog => {
            if s.selected_module()
                .is_some_and(|module| module.kind == ModuleKind::MidiFile)
            {
                s.value_text.clear();
                s.notice.clear();
                s.overlay = Overlay::MidiFile;
            }
        }
        Action::MidiPartDialog => {
            if let Some(MidiSource::File(clip)) = s.selected_module().and_then(|m| m.midi.as_ref())
            {
                s.overlay_index = clip.part;
                s.overlay = Overlay::MidiPart;
            } else {
                s.notice = "Load a MIDI file first".into();
            }
        }
        Action::MidiDevices(devices) => {
            if let Some(module) = s.selected_module().filter(|m| m.kind == ModuleKind::MidiIn) {
                s.overlay_index = match &module.midi {
                    Some(MidiSource::Device(selected)) => devices
                        .iter()
                        .position(|device| device == selected)
                        .map_or(0, |index| index + 1),
                    _ => 0,
                };
                s.midi_devices = devices;
                s.overlay = Overlay::MidiDevice;
            }
        }
        Action::ApplyValue => {
            if let Some((id, p, _)) = s.focused_parameter() {
                if let Some(m) = s.patch.module(id) {
                    if let Ok(v) = s.value_text.parse::<f32>() {
                        if v.is_finite() {
                            let n = m.kind.spec().parameters[p.0 as usize].scale.normalized(v);
                            let id = m.id;
                            reducer(
                                s,
                                Action::Module(
                                    id,
                                    ModuleEvent::Parameter(p, ControlEvent::SetNormalized(n)),
                                ),
                            );
                            s.overlay = Overlay::None;
                        } else {
                            s.notice = "Enter a finite number".into();
                        }
                    } else {
                        s.notice = "Enter a number in the displayed units".into();
                    }
                }
            }
        }
        Action::TogglePlay => {
            s.playing = !s.playing;
            s.revision += 1;
        }
        Action::ToggleMute => {
            s.muted = !s.muted;
            s.revision += 1;
        }
        Action::ToggleCables => s.hide_cables = !s.hide_cables,
        Action::ToggleMotion => s.reduced_motion = !s.reduced_motion,
        Action::Load(json) => match serde_json::from_str::<Patch>(&json) {
            Ok(patch) => match patch.validate() {
                Ok(()) => {
                    s.begin();
                    s.patch = patch;
                    s.next_id = s.next_id.max(
                        s.patch
                            .modules
                            .iter()
                            .map(|m| m.id.0 + 1)
                            .max()
                            .unwrap_or(1),
                    );
                    s.next_cable = s
                        .next_cable
                        .max(s.patch.cables.iter().map(|c| c.id + 1).max().unwrap_or(1));
                    s.selected = s.patch.modules.first().map(|m| m.id);
                    s.focused = None;
                    s.pending_port = None;
                    s.changed(true);
                    s.commit();
                    s.notice = "Patch loaded".into();
                    s.overlay = Overlay::None;
                }
                Err(error) => s.notice = error,
            },
            Err(error) => s.notice = format!("Cannot load patch: {error}"),
        },
        Action::Demo => {
            s.begin();
            let mut patch = Patch::demo();
            let base = s.next_id;
            if base > u64::MAX - 8 || s.next_cable > u64::MAX - 8 {
                s.notice = "Identity limit reached".into();
                s.commit();
                return ReducerResult::changed();
            }
            for m in &mut patch.modules {
                m.id = ModuleId(base + m.id.0 - 1);
            }
            for (i, c) in patch.cables.iter_mut().enumerate() {
                c.from.module = ModuleId(base + c.from.module.0 - 1);
                c.to.module = ModuleId(base + c.to.module.0 - 1);
                c.id = s.next_cable + i as u64;
            }
            s.next_id += patch.modules.len() as u64;
            s.next_cable += patch.cables.len() as u64;
            s.patch = patch;
            s.changed(true);
            s.commit();
            s.repair_focus();
            s.overlay = Overlay::None;
        }
        Action::Notice(text) => s.notice = text,
        Action::Save
        | Action::Open
        | Action::DiscoverMidi
        | Action::ImportMidi(..)
        | Action::Quit => {}
    }
    ReducerResult::changed()
}
