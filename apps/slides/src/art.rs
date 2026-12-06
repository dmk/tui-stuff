use crate::{
    code,
    deck::{Accent, Element, HorizontalAlignment, TextFormat, TextStyle, VerticalAlignment},
    player::Player,
};
use artbox::{
    images::{self, ascii, TerminalImage, TerminalImageConfig, TerminalImageMode},
    Alignment, Font, Renderer, Sprite, SpriteSelection, SpriteVariant, StyledChar,
};
use clap::ValueEnum;
use crossterm::{cursor::MoveTo, queue, terminal};
use image::DynamicImage;
use ratatui::{
    layout::{Alignment as TextAlignment, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Text},
    widgets::{Block, Clear, Paragraph, Wrap},
    Frame,
};
use std::{
    collections::{hash_map::RandomState, BTreeMap},
    hash::BuildHasher,
    io::{self, Write},
    num::NonZeroU32,
};

const INK: Color = Color::Rgb(246, 244, 250);
const SOFT: Color = Color::Rgb(177, 182, 199);
const CODE_BACKGROUND: Color = Color::Rgb(17, 20, 29);
const KITTY_PREFIX: &str = "\x1b_G";

#[derive(Clone, Copy, ValueEnum)]
pub enum GraphicsMode {
    Auto,
    Ascii,
    Kitty,
}

impl GraphicsMode {
    pub fn use_kitty(self) -> bool {
        match self {
            Self::Auto => {
                images::detect_terminal_image_support() == images::TerminalImageSupport::Kitty
                    && std::env::var_os("TMUX").is_none()
                    && std::env::var_os("STY").is_none()
            }
            Self::Ascii => false,
            Self::Kitty => true,
        }
    }
}

pub struct Art {
    display: Renderer,
    plain: Renderer,
    text_buffer: String,
    native: bool,
    slide: Option<((usize, u64), Rect, CellSize)>,
    images: BTreeMap<usize, CachedGraphic>,
    code: BTreeMap<usize, Text<'static>>,
    placements: Vec<(usize, Rect)>,
}

impl Art {
    pub fn new(native: bool) -> Self {
        Self {
            display: Renderer::new(artbox::fonts::stack(&[
                "ansi_regular",
                "terminus",
                "miniwi",
            ])),
            plain: Renderer::new(vec![Font::plain()]),
            text_buffer: String::new(),
            native,
            slide: None,
            images: BTreeMap::new(),
            code: BTreeMap::new(),
            placements: Vec::new(),
        }
    }

    pub fn begin_frame(&mut self) {
        self.placements.clear();
    }

    pub fn render(
        &mut self,
        frame: &mut Frame,
        stage: Rect,
        player: &Player,
        cell: CellSize,
    ) -> u16 {
        let slide = (player.current, player.revision);
        let key = (slide, stage, cell);
        if self.slide != Some(key) {
            if self.slide.map(|(previous, _, _)| previous) != Some(slide) {
                self.code.clear();
            }
            self.slide = Some(key);
            self.images.clear();
        }
        let deck = &player.deck;
        let elements = &deck.slides[player.current].elements;
        let covers: Vec<Rect> = if self.native {
            elements
                .iter()
                .filter_map(|element| match element {
                    Element::Text { bounds, format, .. } if format.background.is_some() => {
                        Some(bounds.area(stage))
                    }
                    Element::Code { bounds, .. } => Some(bounds.area(stage)),
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        for (index, element) in elements.iter().enumerate() {
            if let Element::Image { bounds, src } = element {
                if self.native && player.overlay.is_some() {
                    continue;
                }
                let image = &deck.images[src];
                let area = fit_aspect(
                    bounds.area(stage),
                    f64::from(image.width()) / f64::from(image.height()) / cell.aspect(),
                );
                let size = (area.width, area.height);
                let masks: Vec<Rect> = covers
                    .iter()
                    .filter_map(|cover| {
                        let overlap = cover.intersection(area);
                        (!overlap.is_empty()).then(|| {
                            Rect::new(
                                overlap.x - area.x,
                                overlap.y - area.y,
                                overlap.width,
                                overlap.height,
                            )
                        })
                    })
                    .collect();
                if self
                    .images
                    .get(&index)
                    .is_none_or(|cached| cached.size != size || cached.masks != masks)
                {
                    let graphic = Graphic::new(image, area, cell, self.native, &masks);
                    self.images.insert(
                        index,
                        CachedGraphic {
                            size,
                            masks,
                            graphic,
                        },
                    );
                }
                match &self.images[&index].graphic {
                    Graphic::Kitty(_) => self.placements.push((index, area)),
                    Graphic::Ascii(grid) => paint_grid(frame, area, grid, INK),
                }
            }
        }

        let mut max_scroll = 0;
        for (index, element) in elements.iter().enumerate() {
            match element {
                Element::Text {
                    bounds,
                    text,
                    style,
                    format,
                } => {
                    max_scroll = max_scroll.max(self.render_text(
                        frame,
                        bounds.area(stage),
                        text,
                        *style,
                        format,
                        player,
                    ));
                }
                Element::Code {
                    bounds,
                    code,
                    language,
                } => {
                    let text = self
                        .code
                        .entry(index)
                        .or_insert_with(|| code::highlight(code, language.as_deref()));
                    max_scroll =
                        max_scroll.max(render_code(frame, bounds.area(stage), text, player.scroll));
                }
                Element::Sprite {
                    bounds,
                    variants,
                    color,
                } => render_sprite(
                    frame,
                    bounds.area(stage),
                    variants,
                    color.unwrap_or(deck.accent),
                ),
                Element::Image { .. } => {}
            }
        }
        max_scroll
    }

    fn render_text(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        text: &str,
        kind: TextStyle,
        format: &TextFormat,
        player: &Player,
    ) -> u16 {
        let mut style = match kind {
            TextStyle::Display | TextStyle::Heading => Style::new().fg(INK).bold(),
            TextStyle::Accent => Style::new().fg(player.deck.accent.terminal()),
            TextStyle::Quote => Style::new().fg(INK).italic(),
            TextStyle::Body => Style::new().fg(SOFT),
        };
        if let Some(foreground) = format.foreground {
            style = style.fg(foreground.terminal());
        }
        if let Some(background) = format.background {
            frame.render_widget(Clear, area);
            frame.render_widget(
                Block::new().style(Style::new().bg(background.terminal())),
                area,
            );
        }
        for (modifier, enabled) in [
            (Modifier::BOLD, format.bold),
            (Modifier::ITALIC, format.italic),
            (Modifier::UNDERLINED, format.underline),
            (Modifier::CROSSED_OUT, format.strikethrough),
        ] {
            style = match enabled {
                Some(true) => style.add_modifier(modifier),
                Some(false) => style.remove_modifier(modifier),
                None => style,
            };
        }
        let alignment = match format.horizontal {
            HorizontalAlignment::Left => TextAlignment::Left,
            HorizontalAlignment::Center => TextAlignment::Center,
            HorizontalAlignment::Right => TextAlignment::Right,
        };
        let text = text.trim();
        let fit_display = matches!(kind, TextStyle::Display)
            && text.bytes().all(|byte| matches!(byte, b' '..=b'~'));
        let render = |font: &Renderer, output: &mut String| {
            font.render_into(text, area.width, area.height, output)
        };
        let display = if fit_display {
            render(&self.display, &mut self.text_buffer).ok()
        } else {
            None
        };
        let is_display = display.is_some();
        let fitted = display.or_else(|| render(&self.plain, &mut self.text_buffer).ok());
        if let Some(metrics) = fitted {
            let lines = Text::from_iter(
                self.text_buffer
                    .lines()
                    .take(usize::from(metrics.height))
                    .map(|line| Line::from(line.trim_end())),
            );
            let (area, alignment) = if is_display {
                // Align the FIGlet figure as a unit to keep uneven rows together.
                let spare = area.width.saturating_sub(metrics.width);
                let offset = match alignment {
                    TextAlignment::Left => 0,
                    TextAlignment::Center => spare / 2,
                    TextAlignment::Right => spare,
                };
                (
                    Rect::new(area.x + offset, area.y, area.width - offset, area.height),
                    TextAlignment::Left,
                )
            } else {
                (area, alignment)
            };
            return render_wrapped(
                frame,
                area,
                Paragraph::new(lines).style(style).alignment(alignment),
                player.scroll,
                0,
                format.vertical,
            );
        }

        render_wrapped(
            frame,
            area,
            Paragraph::new(text)
                .style(style)
                .alignment(alignment)
                .wrap(Wrap { trim: true }),
            player.scroll,
            0,
            format.vertical,
        )
    }
}

fn render_code(frame: &mut Frame, area: Rect, text: &Text<'_>, scroll: u16) -> u16 {
    frame.render_widget(Clear, area);
    frame.render_widget(Block::new().style(Style::new().bg(CODE_BACKGROUND)), area);
    let horizontal_padding = (area.width / 32).max(u16::from(area.width >= 4));
    let content = area.inner(Margin::new(horizontal_padding, 0));
    let paragraph = Paragraph::new(text.clone())
        .style(Style::new().fg(INK))
        .wrap(Wrap { trim: false });
    render_wrapped(
        frame,
        content,
        paragraph,
        scroll,
        area.height.div_ceil(8),
        VerticalAlignment::Top,
    )
}

fn render_wrapped(
    frame: &mut Frame,
    area: Rect,
    paragraph: Paragraph<'_>,
    scroll: u16,
    vertical_padding: u16,
    vertical: VerticalAlignment,
) -> u16 {
    let lines = paragraph.line_count(area.width);
    let spare_rows = usize::from(area.height).saturating_sub(lines.max(1));
    let padding = vertical_padding.min((spare_rows / 2) as u16);
    let area = area.inner(Margin::new(0, padding));
    let spare = usize::from(area.height)
        .saturating_sub(lines)
        .min(usize::from(area.height)) as u16;
    let offset = match vertical {
        VerticalAlignment::Top => 0,
        VerticalAlignment::Center => spare / 2,
        VerticalAlignment::Bottom => spare,
    };
    let area = Rect::new(area.x, area.y + offset, area.width, area.height - offset);
    let max_scroll = lines
        .saturating_sub(usize::from(area.height))
        .min(usize::from(u16::MAX)) as u16;
    frame.render_widget(paragraph.scroll((scroll.min(max_scroll), 0)), area);
    max_scroll
}

fn render_sprite(frame: &mut Frame, area: Rect, variants: &[String], color: Accent) {
    let sprite = Sprite::new(
        variants
            .iter()
            .enumerate()
            .map(|(index, text)| {
                SpriteVariant::single(index.to_string(), text.as_str(), Some(color.artbox()))
            })
            .collect(),
    )
    .with_alignment(Alignment::Center);
    if let Ok(rendered) = sprite.render_with(area.width, area.height, SpriteSelection::Auto) {
        paint_grid(frame, area, &rendered.chars, color.terminal());
    }
}

struct CachedGraphic {
    size: (u16, u16),
    masks: Vec<Rect>,
    graphic: Graphic,
}

enum Graphic {
    Kitty(TerminalImage),
    Ascii(Vec<Vec<StyledChar>>),
}

impl Graphic {
    fn new(image: &DynamicImage, area: Rect, cell: CellSize, native: bool, masks: &[Rect]) -> Self {
        if native {
            let (width, height) = cell.pixel_bounds(area);
            let thumbnail;
            let raster = if !masks.is_empty() {
                thumbnail = mask_image(image, width, height, area, masks);
                &thumbnail
            } else if image.width() > width || image.height() > height {
                thumbnail = image.resize(width, height, image::imageops::FilterType::Triangle);
                &thumbnail
            } else {
                image
            };
            let config = TerminalImageConfig::default()
                .with_mode(TerminalImageMode::Kitty)
                .with_size(Some(area.width), Some(area.height));
            if let Ok(rendered) = images::render_image(raster, config) {
                return Self::Kitty(rendered);
            }
        }
        let width = u32::from(area.width) * 2;
        let height = u32::from(area.height) * 2;
        let options = ascii::AsciiOptions {
            mode: ascii::AsciiMode::Block,
            threshold: 24,
            ..Default::default()
        };
        let raster = image.thumbnail(width, height);
        let chars = ascii::render_image_at_size(raster, &options, width, height)
            .map(|rendered| rendered.chars)
            .unwrap_or_default();
        Self::Ascii(chars)
    }
}

fn mask_image(
    image: &DynamicImage,
    width: u32,
    height: u32,
    area: Rect,
    masks: &[Rect],
) -> DynamicImage {
    // Kitty images draw above cell backgrounds. Leave transparent cutouts for opaque boxes.
    let fitted = image
        .resize(width, height, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut pixels = image::RgbaImage::new(width, height);
    let x = i64::from((width - fitted.width()) / 2);
    let y = i64::from((height - fitted.height()) / 2);
    image::imageops::replace(&mut pixels, &fitted, x, y);
    let scale = |cell: u16, cells: u16, pixels: u32| {
        (u64::from(cell) * u64::from(pixels)).div_ceil(u64::from(cells)) as u32
    };
    for mask in masks {
        for y in scale(mask.top(), area.height, height)..scale(mask.bottom(), area.height, height) {
            for x in scale(mask.left(), area.width, width)..scale(mask.right(), area.width, width) {
                pixels[(x, y)].0[3] = 0;
            }
        }
    }
    pixels.into()
}

fn paint_grid(frame: &mut Frame, area: Rect, grid: &[Vec<StyledChar>], default: Color) {
    let buffer = frame.buffer_mut();
    for (y, row) in (area.top()..area.bottom()).zip(grid) {
        for (x, cell) in (area.left()..area.right()).zip(row) {
            if cell.ch != ' ' {
                let color = cell
                    .fg
                    .map_or(default, |rgb| Color::Rgb(rgb.r, rgb.g, rgb.b));
                buffer[(x, y)].set_char(cell.ch).set_fg(color);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct CellSize {
    width: f64,
    height: f64,
}

impl CellSize {
    pub fn detect() -> Self {
        terminal::window_size()
            .ok()
            .filter(|size| size.width > 0 && size.height > 0 && size.columns > 0 && size.rows > 0)
            .map_or(
                Self {
                    width: 8.0,
                    height: 16.0,
                },
                |size| Self {
                    width: f64::from(size.width) / f64::from(size.columns),
                    height: f64::from(size.height) / f64::from(size.rows),
                },
            )
    }

    pub fn aspect(self) -> f64 {
        self.width / self.height
    }

    fn pixel_bounds(self, area: Rect) -> (u32, u32) {
        (
            (f64::from(area.width) * self.width).round().max(1.0) as u32,
            (f64::from(area.height) * self.height).round().max(1.0) as u32,
        )
    }
}

pub fn fit_aspect(area: Rect, width_per_row: f64) -> Rect {
    let width = ((f64::from(area.height) * width_per_row).round() as u16).clamp(1, area.width);
    let height = ((f64::from(area.width) / width_per_row).round() as u16).clamp(1, area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

pub struct KittyLayer {
    placements: Vec<u32>,
    next_number: NonZeroU32,
}

impl KittyLayer {
    pub fn new() -> Self {
        let seed = RandomState::new().hash_one(std::process::id()) as u32;
        Self {
            placements: Vec::new(),
            next_number: NonZeroU32::new(seed).unwrap_or(NonZeroU32::MIN),
        }
    }

    pub fn hide(&mut self) -> io::Result<()> {
        if self.placements.is_empty() {
            return Ok(());
        }
        let mut out = io::stdout().lock();
        for number in &self.placements {
            write!(out, "{KITTY_PREFIX}a=d,d=N,I={number},q=2\x1b\\")?;
        }
        out.flush()?;
        self.placements.clear();
        Ok(())
    }

    pub fn show(&mut self, art: &Art) -> io::Result<()> {
        if art.placements.is_empty() {
            return Ok(());
        }
        let mut out = io::stdout().lock();
        for (index, (key, area)) in art.placements.iter().enumerate() {
            let Graphic::Kitty(image) = &art.images[key].graphic else {
                unreachable!("placed image must use the Kitty protocol");
            };
            let Some(payload) = image.as_str().strip_prefix(KITTY_PREFIX) else {
                return Err(io::Error::other("Artbox returned an invalid Kitty image"));
            };
            let number = self.next_number.get();
            self.next_number = NonZeroU32::new(number.wrapping_add(1)).unwrap_or(NonZeroU32::MIN);
            self.placements.push(number);
            let depth = art.placements.len() - index;
            queue!(out, MoveTo(area.x, area.y))?;
            // Keep the images above the canvas background and below its text.
            write!(out, "{KITTY_PREFIX}I={number},q=2,z=-{depth},{payload}")?;
        }
        out.flush()
    }
}

impl Drop for KittyLayer {
    fn drop(&mut self) {
        let _ = self.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{deck::Deck, ui};
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn text_colors_and_modifiers_render_at_the_aligned_position() {
        let deck = Deck::load(
            r##"{
                "title":"Test", "background":"#202020", "slides":[{
                    "title":"Formatted", "background":"#303030",
                    "elements":[{
                        "type":"text", "bounds":[10,20,50,50], "text":"OK", "style":"quote",
                        "format":{
                            "foreground":"#CCDDFF", "background":"#102030",
                            "horizontal":"right", "vertical":"bottom",
                            "bold":true, "italic":false, "underline":true, "strikethrough":true
                        }
                    }]
                }]
            }"##,
            |_| unreachable!(),
        )
        .unwrap();
        let player = Player::new(deck);
        let mut terminal = Terminal::new(TestBackend::new(20, 10)).unwrap();
        let mut art = Art::new(false);
        terminal
            .draw(|frame| {
                let area = frame.area();
                assert_eq!(
                    ui::render_stage(
                        frame,
                        area,
                        &player,
                        &mut art,
                        CellSize {
                            width: 8.0,
                            height: 16.0
                        }
                    ),
                    0
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(0, 0)].bg, Color::Rgb(48, 48, 48));
        assert_eq!(buffer[(2, 2)].bg, Color::Rgb(16, 32, 48));
        assert_eq!(buffer[(2, 2)].symbol(), " ");
        let text = &buffer[(10, 6)];
        assert_eq!(text.symbol(), "O");
        assert_eq!(text.fg, Color::Rgb(204, 221, 255));
        assert!(text
            .modifier
            .contains(Modifier::BOLD | Modifier::UNDERLINED | Modifier::CROSSED_OUT));
        assert!(!text.modifier.contains(Modifier::ITALIC));
    }

    #[test]
    fn opaque_boxes_cut_out_only_their_kitty_cells() {
        let source = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            8,
            4,
            image::Rgba([50, 100, 150, 255]),
        ));
        let masks = [Rect::new(1, 0, 1, 1)];
        let result = mask_image(&source, 8, 4, Rect::new(12, 5, 4, 2), &masks).to_rgba8();
        for (x, y, pixel) in result.enumerate_pixels() {
            let covered = (2..4).contains(&x) && y < 2;
            assert_eq!(pixel.0[3], if covered { 0 } else { 255 });
        }
    }
}
