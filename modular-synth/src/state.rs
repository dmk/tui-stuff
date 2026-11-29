use crate::{midi::MidiDevice, model::*};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overlay {
    #[default]
    None,
    Menu,
    Picker,
    Help,
    Value,
    MidiFile,
    MidiPart,
    MidiDevice,
}
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: u8,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: -4.,
            y: -3.,
            zoom: 0,
        }
    }
}
impl Camera {
    pub fn scale(self) -> f32 {
        [1., 0.75, 0.5, 0.35, 0.25, 0.125][self.zoom as usize]
    }
    pub fn screen(self, p: Point) -> Point {
        Point::new((p.x - self.x) * self.scale(), (p.y - self.y) * self.scale())
    }
    pub fn world(self, p: Point) -> Point {
        Point::new(p.x / self.scale() + self.x, p.y / self.scale() + self.y)
    }
}
pub struct AppState {
    pub patch: Patch,
    pub selected: Option<ModuleId>,
    pub focused: Option<usize>,
    pub step_cursor: u8,
    pub camera: Camera,
    pub overlay: Overlay,
    pub overlay_index: usize,
    pub query: String,
    pub value_text: String,
    pub midi_devices: Vec<MidiDevice>,
    pub notice: String,
    pub pending_port: Option<Endpoint>,
    pub playing: bool,
    pub muted: bool,
    pub hide_cables: bool,
    pub reduced_motion: bool,
    pub revision: u64,
    pub topology: u64,
    pub next_id: u64,
    pub next_cable: u64,
    pub undo: Vec<Patch>,
    pub redo: Vec<Patch>,
    pub gesture: Option<Patch>,
}
impl Default for AppState {
    fn default() -> Self {
        Self {
            patch: Patch::demo(),
            selected: Some(ModuleId(1)),
            focused: None,
            step_cursor: 0,
            camera: Camera::default(),
            overlay: Overlay::None,
            overlay_index: 0,
            query: String::new(),
            value_text: String::new(),
            midi_devices: Vec::new(),
            notice: String::new(),
            pending_port: None,
            playing: true,
            muted: false,
            hide_cables: false,
            reduced_motion: false,
            revision: 1,
            topology: 1,
            next_id: 8,
            next_cable: 8,
            undo: vec![],
            redo: vec![],
            gesture: None,
        }
    }
}
impl AppState {
    pub fn selected_module(&self) -> Option<&Module> {
        self.patch.module(self.selected?)
    }
    pub fn focused_parameter(&self) -> Option<(ModuleId, ParamId, f32)> {
        let m = self.selected_module()?;
        let c = m.kind.spec().controls.get(self.focused?)?;
        let p = if c.kind == ControlKind::Steps {
            ParamId(self.step_cursor + 2)
        } else {
            c.kind.param()?
        };
        Some((m.id, p, m.values[p.0 as usize]))
    }
    pub fn begin(&mut self) {
        if self.gesture.is_none() {
            self.gesture = Some(self.patch.clone());
        }
    }
    pub fn commit(&mut self) {
        if let Some(before) = self.gesture.take() {
            if before != self.patch {
                if self.undo.len() == 100 {
                    self.undo.remove(0);
                }
                self.undo.push(before);
                self.redo.clear();
            }
        }
    }
    pub fn changed(&mut self, topology: bool) {
        self.revision += 1;
        if topology {
            self.topology += 1;
        }
    }
    pub fn repair_focus(&mut self) {
        if self
            .selected
            .is_some_and(|id| self.patch.module(id).is_none())
        {
            self.selected = self.patch.modules.first().map(|m| m.id);
            self.focused = None;
        }
        if self
            .pending_port
            .is_some_and(|e| self.patch.port(e).is_none())
        {
            self.pending_port = None;
        }
    }
    pub fn available(&self) -> Vec<ModuleKind> {
        let query = self.query.to_lowercase();
        ModuleKind::ALL
            .into_iter()
            .filter(|k| k.spec().name.to_lowercase().contains(&query))
            .collect()
    }
}
