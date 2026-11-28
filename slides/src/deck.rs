use image::DynamicImage;
use ratatui::{layout::Rect, style::Color};
use serde::{de, Deserialize, Deserializer};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deck {
    pub title: String,
    #[serde(default)]
    pub accent: Accent,
    pub slides: Vec<Slide>,
    #[serde(skip)]
    pub images: BTreeMap<PathBuf, DynamicImage>,
}

impl Deck {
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
                match element {
                    Element::Text { text, .. } if text.trim().is_empty() => {
                        return Err(format!("{} needs text", location()));
                    }
                    Element::Code { code, .. } if code.trim().is_empty() => {
                        return Err(format!("{} needs code", location()));
                    }
                    Element::Sprite { variants, .. } => {
                        if variants.is_empty() || variants.iter().any(|art| art.trim().is_empty()) {
                            return Err(format!("{} needs non-empty sprite variants", location()));
                        }
                        if variants.iter().any(|art| {
                            art.bytes()
                                .any(|byte| !matches!(byte, b' '..=b'~' | b'\n' | b'\r'))
                        }) {
                            return Err(format!(
                                "{} sprite variants must use printable ASCII",
                                location()
                            ));
                        }
                    }
                    Element::Image { src, .. } => {
                        if src.is_absolute() || src.as_os_str().is_empty() {
                            return Err(format!(
                                "{} needs an image path relative to the deck",
                                location()
                            ));
                        }
                        if !deck.images.contains_key(src) {
                            let error =
                                |detail| format!("{} ({}): {detail}", location(), src.display());
                            let bytes = read(src).map_err(|err| error(err.to_string()))?;
                            let raster = image::load_from_memory(&bytes)
                                .map_err(|err| error(err.to_string()))?;
                            deck.images.insert(src.clone(), raster);
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(deck)
    }
}

#[derive(Clone, Copy)]
pub struct Accent(u8, u8, u8);

impl Accent {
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

impl<'de> Deserialize<'de> for Accent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        let hex = value
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or_else(|| de::Error::custom("color must be in #RRGGBB format"))?;
        Ok(Self((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slide {
    pub title: String,
    pub elements: Vec<Element>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Element {
    Text {
        bounds: Bounds,
        text: String,
        #[serde(default)]
        style: TextStyle,
    },
    Code {
        bounds: Bounds,
        code: String,
        language: Option<String>,
    },
    Sprite {
        bounds: Bounds,
        variants: Vec<String>,
        color: Option<Accent>,
    },
    Image {
        bounds: Bounds,
        src: PathBuf,
    },
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextStyle {
    Display,
    Heading,
    Accent,
    Quote,
    #[default]
    Body,
}

#[derive(Clone, Copy, Deserialize)]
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
