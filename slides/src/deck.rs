use image::DynamicImage;
use ratatui::{layout::Rect, style::Color};
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    pub title: String,
    #[serde(default)]
    pub accent: Accent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Accent>,
    pub slides: Vec<Slide>,
    #[serde(skip)]
    pub images: BTreeMap<PathBuf, DynamicImage>,
}

impl Deck {
    pub fn new(title: String) -> Self {
        Self {
            title,
            accent: Accent::default(),
            background: None,
            slides: vec![Slide {
                title: "Untitled slide".into(),
                background: None,
                elements: Vec::new(),
            }],
            images: BTreeMap::new(),
        }
    }

    pub fn load(
        source: &str,
        mut read: impl FnMut(&Path) -> io::Result<Vec<u8>>,
    ) -> Result<Self, String> {
        let mut deck: Self = serde_json::from_str(source).map_err(|error| error.to_string())?;
        if deck.title.trim().is_empty() || deck.slides.is_empty() {
            return Err("a deck needs a title and at least one slide".into());
        }
        for (slide_index, slide) in deck.slides.iter().enumerate() {
            if slide.title.trim().is_empty() {
                return Err(format!("slide {} needs a title", slide_index + 1));
            }
            for (index, element) in slide.elements.iter().enumerate() {
                let location = || format!("slide {}, element {}", slide_index + 1, index + 1);
                element
                    .validate()
                    .map_err(|error| format!("{} {error}", location()))?;
                if let Some(src) = element.image_source() {
                    if !deck.images.contains_key(src) {
                        let raster = read_image(src, &mut read)
                            .map_err(|error| format!("{} {error}", location()))?;
                        deck.images.insert(src.to_path_buf(), raster);
                    }
                }
            }
        }
        Ok(deck)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent(u8, u8, u8);

impl Accent {
    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self(red, green, blue)
    }

    pub fn terminal(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }

    pub fn artbox(self) -> artbox::Color {
        artbox::Color::rgb(self.0, self.1, self.2)
    }
}

impl Default for Accent {
    fn default() -> Self {
        Self(185, 174, 248)
    }
}

impl Accent {
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let hex = value
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or("color must be in #RRGGBB format")?;
        Ok(Self((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
    }
}

impl Serialize for Accent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

impl<'de> Deserialize<'de> for Accent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Accent>,
    pub elements: Vec<Element>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Element {
    Text {
        bounds: Bounds,
        text: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default, skip_serializing_if = "TextFormat::is_default")]
        format: TextFormat,
    },
    Code {
        bounds: Bounds,
        code: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    Sprite {
        bounds: Bounds,
        variants: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        color: Option<Accent>,
    },
    Image {
        bounds: Bounds,
        src: PathBuf,
    },
}

impl Element {
    pub fn bounds(&self) -> Bounds {
        match self {
            Self::Text { bounds, .. }
            | Self::Code { bounds, .. }
            | Self::Sprite { bounds, .. }
            | Self::Image { bounds, .. } => *bounds,
        }
    }

    pub fn bounds_mut(&mut self) -> &mut Bounds {
        match self {
            Self::Text { bounds, .. }
            | Self::Code { bounds, .. }
            | Self::Sprite { bounds, .. }
            | Self::Image { bounds, .. } => bounds,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        match self {
            Self::Text { text, .. } if text.trim().is_empty() => Err("needs text"),
            Self::Code { code, .. } if code.trim().is_empty() => Err("needs code"),
            Self::Sprite { variants, .. }
                if variants.is_empty() || variants.iter().any(|art| art.trim().is_empty()) =>
            {
                Err("needs non-empty sprite variants")
            }
            Self::Sprite { variants, .. }
                if variants.iter().any(|art| {
                    art.bytes()
                        .any(|byte| !matches!(byte, b' '..=b'~' | b'\n' | b'\r'))
                }) =>
            {
                Err("sprite variants must use printable ASCII")
            }
            Self::Image { src, .. } if src.is_absolute() || src.as_os_str().is_empty() => {
                Err("needs an image path relative to the deck")
            }
            _ => Ok(()),
        }
    }

    pub fn image_source(&self) -> Option<&Path> {
        match self {
            Self::Image { src, .. } => Some(src),
            _ => None,
        }
    }
}

pub fn read_image(
    src: &Path,
    mut read: impl FnMut(&Path) -> io::Result<Vec<u8>>,
) -> Result<DynamicImage, String> {
    let error = |error| format!("({}): {error}", src.display());
    let bytes = read(src).map_err(|err| error(err.to_string()))?;
    image::load_from_memory(&bytes).map_err(|err| error(err.to_string()))
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    Display,
    Heading,
    Accent,
    Quote,
    #[default]
    Body,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextFormat {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreground: Option<Accent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Accent>,
    #[serde(skip_serializing_if = "HorizontalAlignment::is_default")]
    pub horizontal: HorizontalAlignment,
    #[serde(skip_serializing_if = "VerticalAlignment::is_default")]
    pub vertical: VerticalAlignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
}

impl TextFormat {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalAlignment {
    #[default]
    Left,
    Center,
    Right,
}

impl HorizontalAlignment {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlignment {
    #[default]
    Top,
    Center,
    Bottom,
}

impl VerticalAlignment {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(try_from = "[f64; 4]")]
pub struct Bounds([f64; 4]);

impl TryFrom<[f64; 4]> for Bounds {
    type Error = &'static str;

    fn try_from(values: [f64; 4]) -> Result<Self, Self::Error> {
        let [x, y, width, height] = values;
        if !values.iter().all(|value| (0.0..=100.0).contains(value))
            || width == 0.0
            || height == 0.0
            || x + width > 100.0 + 100.0 * f64::EPSILON
            || y + height > 100.0 + 100.0 * f64::EPSILON
        {
            return Err("bounds must be [x, y, width, height] percentages inside the slide");
        }
        Ok(Self(values))
    }
}

impl Bounds {
    pub fn percentages(self) -> [f64; 4] {
        self.0
    }

    pub fn nudge(&mut self, dx: f64, dy: f64, resize: bool) -> bool {
        let original = self.0;
        if resize {
            self.resize_corner(dx, dy, false, false);
        } else {
            let [x, y, width, height] = original;
            self.0[0] = (x + dx).clamp(0.0, 100.0 - width);
            self.0[1] = (y + dy).clamp(0.0, 100.0 - height);
        }
        self.0 != original
    }

    pub fn resize_corner(&mut self, dx: f64, dy: f64, left: bool, top: bool) {
        fn axis(start: f64, size: f64, delta: f64, leading: bool) -> (f64, f64) {
            if delta == 0.0 {
                return (start, size);
            }
            let minimum = size.min(1.0);
            if leading {
                let end = (start + size).min(100.0);
                let origin = (start + delta).clamp(0.0, (end - minimum).max(0.0));
                (origin, (end - origin).max(minimum))
            } else {
                (
                    start,
                    (size + delta).clamp(minimum, (100.0 - start).max(size)),
                )
            }
        }

        let [x, y, width, height] = self.0;
        let (x, width) = axis(x, width, dx, left);
        let (y, height) = axis(y, height, dy, top);
        self.0 = [x, y, width, height];
    }

    pub fn area(self, parent: Rect) -> Rect {
        let [x, y, width, height] = self.0;
        let scale =
            |relative: f64, extent: u16| (relative * f64::from(extent) / 100.0).round() as u16;
        let left = scale(x, parent.width).min(parent.width - 1);
        let top = scale(y, parent.height).min(parent.height - 1);
        let right = scale(x + width, parent.width).max(left + 1);
        let bottom = scale(y + height, parent.height).max(top + 1);
        Rect::new(parent.x + left, parent.y + top, right - left, bottom - top)
    }
}
