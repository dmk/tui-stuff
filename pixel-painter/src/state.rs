use serde::{Deserialize, Serialize};
use tui_dispatch::debug::{DebugSection, DebugState};

pub const MAX_SIZE: usize = 128;
pub const MAX_LAYERS: usize = 12;
pub const HISTORY_LIMIT: usize = 64;
pub const PALETTE: [[u8; 3]; 16] = [
    [24, 28, 44],
    [70, 73, 100],
    [132, 139, 157],
    [242, 240, 231],
    [189, 65, 88],
    [242, 112, 93],
    [250, 175, 98],
    [252, 218, 132],
    [64, 112, 88],
    [107, 173, 110],
    [174, 215, 133],
    [94, 202, 193],
    [69, 99, 161],
    [110, 158, 218],
    [157, 114, 190],
    [226, 160, 202],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
    Picker,
    Line,
    Rectangle,
    FilledRectangle,
}
impl Tool {
    pub const ALL: [Self; 7] = [
        Self::Pencil,
        Self::Eraser,
        Self::Fill,
        Self::Picker,
        Self::Line,
        Self::Rectangle,
        Self::FilledRectangle,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Pencil => "Brush",
            Self::Eraser => "Erase",
            Self::Fill => "Fill",
            Self::Picker => "Pick",
            Self::Line => "Line",
            Self::Rectangle => "Rect",
            Self::FilledRectangle => "Solid",
        }
    }
    pub fn key(self) -> char {
        match self {
            Self::Pencil => 'b',
            Self::Eraser => 'e',
            Self::Fill => 'f',
            Self::Picker => 'i',
            Self::Line => 'l',
            Self::Rectangle => 'r',
            Self::FilledRectangle => 't',
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    pub pixels: Vec<Option<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub version: u8,
    pub width: usize,
    pub height: usize,
    /// Bottom to top; transparent pixels reveal the layers below.
    pub layers: Vec<Layer>,
    pub active: usize,
}
impl Document {
    pub fn new(width: usize, height: usize) -> Self {
        let width = width.clamp(1, MAX_SIZE);
        let height = height.clamp(1, MAX_SIZE);
        Self {
            version: 1,
            width,
            height,
            layers: vec![Layer {
                name: "Layer 1".into(),
                visible: true,
                locked: false,
                opacity: 100,
                pixels: vec![None; width * height],
            }],
            active: 0,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported project version".into());
        }
        if !(1..=MAX_SIZE).contains(&self.width) || !(1..=MAX_SIZE).contains(&self.height) {
            return Err("Canvas dimensions must be 1–128".into());
        }
        if self.layers.is_empty()
            || self.layers.len() > MAX_LAYERS
            || self.active >= self.layers.len()
        {
            return Err("Invalid layer count or selection".into());
        }
        for layer in &self.layers {
            if layer.pixels.len() != self.width * self.height
                || layer.opacity > 100
                || layer.name.chars().count() > 24
                || layer.name.trim().is_empty()
                || layer.name.chars().any(char::is_control)
                || layer
                    .pixels
                    .iter()
                    .flatten()
                    .any(|&c| c as usize >= PALETTE.len())
            {
                return Err("Invalid layer data".into());
            }
        }
        Ok(())
    }
    pub fn from_json(json: &str) -> Result<Self, String> {
        if json.len() > 1_000_000 {
            return Err("Project is too large (maximum 1 MB)".into());
        }
        let doc: Self =
            serde_json::from_str(json).map_err(|_| "Invalid Pixel Painter project".to_string())?;
        doc.validate()?;
        Ok(doc)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("document serialization")
    }
    pub fn index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then(|| y * self.width + x)
    }
    pub fn editable(&self) -> bool {
        let layer = &self.layers[self.active];
        layer.visible && !layer.locked && layer.opacity > 0
    }
    pub fn composite(&self, x: usize, y: usize) -> [u8; 4] {
        let Some(index) = self.index(x, y) else {
            return [0; 4];
        };
        let mut rgb = [0_f64; 3];
        let mut alpha = 0_f64;
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            if let Some(color) = layer.pixels[index] {
                let a = f64::from(layer.opacity) / 100.0;
                for channel in 0..3 {
                    rgb[channel] =
                        f64::from(PALETTE[color as usize][channel]) * a + rgb[channel] * (1.0 - a);
                }
                alpha = a + alpha * (1.0 - a);
            }
        }
        if alpha == 0.0 {
            return [0; 4];
        }
        [
            (rgb[0] / alpha).round() as u8,
            (rgb[1] / alpha).round() as u8,
            (rgb[2] / alpha).round() as u8,
            (alpha * 255.0).round() as u8,
        ]
    }
    pub fn picked_color(&self, x: usize, y: usize) -> Option<u8> {
        let index = self.index(x, y)?;
        self.layers
            .iter()
            .rev()
            .filter(|layer| layer.visible && layer.opacity > 0)
            .find_map(|layer| layer.pixels[index])
    }
}

#[derive(Clone, Debug)]
pub struct NewCanvasForm {
    pub values: [String; 2],
    pub field: usize,
    pub replace: bool,
    pub error: Option<&'static str>,
}
impl NewCanvasForm {
    pub fn new(doc: &Document) -> Self {
        Self {
            values: [doc.width.to_string(), doc.height.to_string()],
            field: 0,
            replace: true,
            error: None,
        }
    }
    pub fn dimensions(&self) -> Result<(usize, usize), (usize, &'static str)> {
        let parse = |field: usize| {
            self.values[field]
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=MAX_SIZE).contains(n))
                .ok_or((field, "Use a size from 1 to 128"))
        };
        Ok((parse(0)?, parse(1)?))
    }
}

#[derive(Clone, Debug)]
pub struct Stroke {
    pub before: Document,
    pub start: (usize, usize),
    pub last: (usize, usize),
    pub erase: bool,
    pub tool: Tool,
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub doc: Document,
    pub tool: Tool,
    pub color: u8,
    pub secondary: u8,
    pub brush: usize,
    pub cursor: (usize, usize),
    pub camera: (usize, usize),
    pub zoom: usize,
    pub undo: Vec<Document>,
    pub redo: Vec<Document>,
    pub stroke: Option<Stroke>,
    pub rename: Option<String>,
    pub new_canvas: Option<NewCanvasForm>,
    pub help: bool,
    pub help_page: usize,
    pub layers_visible: bool,
    pub status: String,
}
impl Default for AppState {
    fn default() -> Self {
        Self::new(32, 24)
    }
}
impl AppState {
    pub fn new(width: usize, height: usize) -> Self {
        let doc = Document::new(width, height);
        let center = (doc.width / 2, doc.height / 2);
        Self {
            doc,
            tool: Tool::Pencil,
            color: 11,
            secondary: 3,
            brush: 1,
            cursor: center,
            camera: center,
            zoom: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            stroke: None,
            rename: None,
            new_canvas: None,
            help: false,
            help_page: 0,
            layers_visible: true,
            status: "click / drag paint · right-click erase".into(),
        }
    }
    pub fn remember(&mut self, before: Document) {
        if before == self.doc {
            return;
        }
        if self.undo.len() >= HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
    }
    pub fn modal(&self) -> bool {
        self.help || self.rename.is_some() || self.new_canvas.is_some()
    }
}
impl DebugState for AppState {
    fn debug_sections(&self) -> Vec<DebugSection> {
        vec![DebugSection::new("Pixel Painter")
            .entry(
                "canvas",
                format!("{} × {}", self.doc.width, self.doc.height),
            )
            .entry("layers", self.doc.layers.len().to_string())
            .entry(
                "active layer",
                self.doc.layers[self.doc.active].name.clone(),
            )
            .entry("tool", format!("{:?}", self.tool))
            .entry("cursor", format!("{:?}", self.cursor))
            .entry(
                "undo / redo",
                format!("{} / {}", self.undo.len(), self.redo.len()),
            )]
    }
}
