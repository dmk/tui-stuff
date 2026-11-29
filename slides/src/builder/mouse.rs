use super::{Builder, Dialog, Focus, Outcome};
use crate::deck::{Accent, Bounds, Element};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::ops::Range;

#[derive(Clone, Copy)]
pub enum Hit {
    Key(KeyCode, KeyModifiers),
    Add(Focus),
    Select(Focus, usize),
    Field(usize),
    Choice(usize),
    Swatch(Option<Accent>),
    Resize(Corner),
}

#[derive(Default)]
pub struct HitMap {
    pub stage: Rect,
    pub slides: Rect,
    pub elements: Rect,
    pub editor: Rect,
    pub fields: Rect,
    targets: Vec<(Rect, Hit)>,
}

impl HitMap {
    pub fn push(&mut self, area: Rect, hit: Hit) {
        self.targets.push((area, hit));
    }

    pub fn rows(
        &mut self,
        area: Rect,
        offset: u16,
        indices: Range<usize>,
        target: impl Fn(usize) -> Hit,
    ) {
        for (row, index) in indices.enumerate() {
            self.push(crate::ui::row(area, row as u16 + offset), target(index));
        }
    }

    fn target(&self, point: Position) -> Option<Hit> {
        self.targets
            .iter()
            .rev()
            .find(|(area, _)| area.contains(point))
            .map(|(_, hit)| *hit)
    }

    fn pane(&self, point: Position) -> Option<Focus> {
        if self.slides.contains(point) {
            Some(Focus::Slides)
        } else if self.elements.contains(point) {
            Some(Focus::Elements)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
pub struct Corner {
    pub left: bool,
    pub top: bool,
}

pub fn handles(stage: Rect, bounds: Rect) -> [(Position, Corner, char); 4] {
    let left = bounds.x.saturating_sub(1).max(stage.left());
    let right = bounds.right().min(stage.right() - 1);
    let top = bounds.y.saturating_sub(1).max(stage.top());
    let bottom = bounds.bottom().min(stage.bottom() - 1);
    [
        (
            Position::new(left, top),
            Corner {
                left: true,
                top: true,
            },
            '╭',
        ),
        (
            Position::new(right, top),
            Corner {
                left: false,
                top: true,
            },
            '╮',
        ),
        (
            Position::new(left, bottom),
            Corner {
                left: true,
                top: false,
            },
            '╰',
        ),
        (
            Position::new(right, bottom),
            Corner {
                left: false,
                top: false,
            },
            '╯',
        ),
    ]
}

#[derive(Clone, Copy)]
pub struct Drag {
    start: Position,
    stage: Rect,
    original: Bounds,
    corner: Option<Corner>,
    was_dirty: bool,
}

impl Drag {
    fn bounds_at(self, point: Position) -> Bounds {
        let percent = |current: u16, start: u16, extent: u16| {
            let cells = f64::from(current) - f64::from(start);
            (cells * 1000.0 / f64::from(extent)).round() / 10.0
        };
        let dx = percent(point.x, self.start.x, self.stage.width);
        let dy = percent(point.y, self.start.y, self.stage.height);
        let mut bounds = self.original;
        if let Some(corner) = self.corner {
            bounds.resize_corner(dx, dy, corner.left, corner.top);
        } else {
            bounds.nudge(dx, dy, false);
        }
        bounds
    }
}

impl Builder {
    pub fn mouse(&mut self, event: MouseEvent, hits: &HitMap) -> Outcome {
        use MouseEventKind::*;
        use Outcome::*;
        let point = Position::new(event.column, event.row);
        if matches!(event.kind, Down(MouseButton::Left)) {
            self.drag = None;
        }

        if let Some(Dialog::Form(form)) = &mut self.dialog {
            if form.mouse(event, hits.editor) {
                return Redraw;
            }
            if hits.fields.contains(point) && matches!(event.kind, ScrollUp | ScrollDown) {
                let delta = if event.kind == ScrollUp { -1 } else { 1 };
                form.selected = form
                    .selected
                    .saturating_add_signed(delta)
                    .min(form.fields.len() - 1);
                return Redraw;
            }
        }
        match event.kind {
            Down(MouseButton::Left) => {
                if let Some(target) = hits.target(point) {
                    return self.click(target, point, hits.stage);
                }
                if self.dialog.is_some() {
                    return Unchanged;
                }
                if let Some(focus) = hits.pane(point) {
                    self.focus = focus;
                    self.notice = None;
                    return Redraw;
                }
                if hits.stage.contains(point) {
                    self.focus = Focus::Elements;
                    self.notice = None;
                    if let Some(index) = element_at(&self.slide().elements, hits.stage, point) {
                        self.element = index;
                        self.begin_drag(point, hits.stage, None);
                    }
                    return Redraw;
                }
            }
            Drag(MouseButton::Left) | Up(MouseButton::Left) => {
                if let Some(drag) = self.drag {
                    if matches!(event.kind, Up(MouseButton::Left)) {
                        self.drag = None;
                    }
                    if drag.stage == hits.stage && self.update_drag(drag, point) {
                        return Redraw;
                    }
                }
            }
            ScrollUp | ScrollDown if self.dialog.is_none() && self.drag.is_none() => {
                if let Some(focus) = hits.pane(point) {
                    self.focus = focus;
                    self.notice = None;
                    self.select(if event.kind == ScrollUp { -1 } else { 1 });
                    return Redraw;
                }
            }
            _ => {}
        }
        Unchanged
    }

    fn click(&mut self, target: Hit, point: Position, stage: Rect) -> Outcome {
        match target {
            Hit::Key(code, modifiers) => return self.key(KeyEvent::new(code, modifiers)),
            Hit::Add(focus) => {
                self.focus = focus;
                return self.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
            }
            Hit::Select(focus, index) => {
                self.focus = focus;
                self.notice = None;
                match focus {
                    Focus::Slides => self.select_slide(index),
                    Focus::Elements => self.element = index,
                }
            }
            Hit::Field(index) => {
                if let Some(Dialog::Form(form)) = &mut self.dialog {
                    form.selected = index;
                }
            }
            Hit::Choice(index) => {
                if let Some(Dialog::Form(form)) = &mut self.dialog {
                    form.choose(index);
                }
            }
            Hit::Swatch(color) => {
                if let Some(Dialog::Form(form)) = &mut self.dialog {
                    form.pick_color(color);
                }
            }
            Hit::Resize(corner) => self.begin_drag(point, stage, Some(corner)),
        }
        Outcome::Redraw
    }

    fn begin_drag(&mut self, point: Position, stage: Rect, corner: Option<Corner>) {
        self.drag = self.selected_element().map(|element| Drag {
            start: point,
            stage,
            original: element.bounds(),
            corner,
            was_dirty: self.dirty,
        });
    }

    fn update_drag(&mut self, drag: Drag, point: Position) -> bool {
        let bounds = drag.bounds_at(point);
        let element = &mut self.player.deck.slides[self.player.current].elements[self.element];
        if element.bounds().percentages() == bounds.percentages() {
            return false;
        }
        *element.bounds_mut() = bounds;
        self.dirty = drag.was_dirty || bounds.percentages() != drag.original.percentages();
        self.notice = None;
        true
    }

    pub fn cancel_drag(&mut self) -> bool {
        if let Some(drag) = self.drag.take() {
            self.update_drag(drag, drag.start);
            true
        } else {
            false
        }
    }
}

fn element_at(elements: &[Element], stage: Rect, point: Position) -> Option<usize> {
    let contains = |element: &Element| element.bounds().area(stage).contains(point);
    elements
        .iter()
        .rposition(|element| !matches!(element, Element::Image { .. }) && contains(element))
        .or_else(|| elements.iter().rposition(contains))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::TextStyle;
    use std::path::PathBuf;

    fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn drag_picks_topmost_element_clamps_to_slide_and_cancels() {
        use MouseEventKind::*;
        let deck = tempfile::tempdir().unwrap();
        let mut builder = Builder::open(PathBuf::from(deck.path()).join("test.json")).unwrap();
        let bounds = Bounds::try_from([20.0, 20.0, 30.0, 30.0]).unwrap();
        for text in ["back", "front"] {
            builder.player.deck.slides[0].elements.push(Element::Text {
                bounds,
                text: text.into(),
                style: TextStyle::Body,
                format: Default::default(),
            });
        }
        builder.dirty = false;
        let hits = HitMap {
            stage: Rect::new(10, 10, 100, 50),
            ..HitMap::default()
        };
        builder.mouse(event(Down(MouseButton::Left), 31, 21), &hits);
        assert_eq!(builder.element, 1);
        assert!(!builder.dirty);
        builder.mouse(event(Drag(MouseButton::Left), 41, 26), &hits);
        assert_eq!(
            builder.selected_element().unwrap().bounds().percentages(),
            [30.0, 30.0, 30.0, 30.0]
        );
        builder.mouse(event(Drag(MouseButton::Left), 151, 89), &hits);
        assert_eq!(
            builder.selected_element().unwrap().bounds().percentages(),
            [70.0, 70.0, 30.0, 30.0]
        );
        assert!(builder.cancel_drag());
        assert_eq!(
            builder.selected_element().unwrap().bounds().percentages(),
            bounds.percentages()
        );
        assert!(!builder.dirty);
    }

    #[test]
    fn drag_from_top_left_keeps_the_opposite_corner_fixed() {
        let original = Bounds::try_from([20.0, 20.0, 30.0, 30.0]).unwrap();
        let drag = Drag {
            stage: Rect::new(10, 10, 100, 50),
            start: Position::new(29, 19),
            original,
            corner: Some(Corner {
                left: true,
                top: true,
            }),
            was_dirty: false,
        };
        assert_eq!(
            drag.bounds_at(Position::new(19, 14)).percentages(),
            [10.0, 10.0, 40.0, 40.0]
        );
        assert_eq!(
            drag.bounds_at(Position::new(98, 50)).percentages(),
            [49.0, 49.0, 1.0, 1.0]
        );
    }
}
