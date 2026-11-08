use super::{action::Action, state::*};

/// Integer line interpolation prevents holes during fast pointer strokes.
pub fn line_points(from: (usize, usize), to: (usize, usize)) -> Vec<(usize, usize)> {
    let (mut x, mut y) = (from.0 as i32, from.1 as i32);
    let (tx, ty) = (to.0 as i32, to.1 as i32);
    let (dx, dy) = ((tx - x).abs(), -(ty - y).abs());
    let (sx, sy) = (if x < tx { 1 } else { -1 }, if y < ty { 1 } else { -1 });
    let mut error = dx + dy;
    let mut points = Vec::new();
    loop {
        points.push((x as usize, y as usize));
        if x == tx && y == ty {
            break;
        }
        let e = 2 * error;
        if e >= dy {
            error += dy;
            x += sx;
        }
        if e <= dx {
            error += dx;
            y += sy;
        }
    }
    points
}

fn dab(state: &mut AppState, x: usize, y: usize, erase: bool) {
    let pixel = if erase { None } else { Some(state.color) };
    let radius = (state.brush - 1) / 2;
    let start_x = x.saturating_sub(radius);
    let start_y = y.saturating_sub(radius);
    for py in start_y..(start_y + state.brush).min(state.doc.height) {
        for px in start_x..(start_x + state.brush).min(state.doc.width) {
            state.doc.layers[state.doc.active].pixels[py * state.doc.width + px] = pixel;
        }
    }
}
pub fn shape_points(tool: Tool, start: (usize, usize), end: (usize, usize)) -> Vec<(usize, usize)> {
    if tool == Tool::Line {
        return line_points(start, end);
    }
    let (left, right) = (start.0.min(end.0), start.0.max(end.0));
    let (top, bottom) = (start.1.min(end.1), start.1.max(end.1));
    let mut points = Vec::new();
    for y in top..=bottom {
        for x in left..=right {
            if tool == Tool::FilledRectangle || x == left || x == right || y == top || y == bottom {
                points.push((x, y));
            }
        }
    }
    points
}
fn fill(state: &mut AppState, x: usize, y: usize, erase: bool) {
    let index = y * state.doc.width + x;
    let pixels = &mut state.doc.layers[state.doc.active].pixels;
    let target = pixels[index];
    let replacement = if erase { None } else { Some(state.color) };
    if target == replacement {
        return;
    }
    let mut stack = vec![(x, y)];
    pixels[index] = replacement;
    while let Some((x, y)) = stack.pop() {
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < state.doc.width && ny < state.doc.height {
                let i = ny * state.doc.width + nx;
                if pixels[i] == target {
                    pixels[i] = replacement;
                    stack.push((nx, ny));
                }
            }
        }
    }
}
fn finish(state: &mut AppState) {
    if let Some(stroke) = state.stroke.take() {
        if matches!(
            stroke.tool,
            Tool::Line | Tool::Rectangle | Tool::FilledRectangle
        ) {
            for (x, y) in shape_points(stroke.tool, stroke.start, stroke.last) {
                dab(state, x, y, stroke.erase);
            }
        }
        state.remember(stroke.before);
    }
}
fn begin(state: &mut AppState, x: usize, y: usize, erase: bool) {
    if state.doc.index(x, y).is_none() {
        return;
    }
    finish(state);
    state.cursor = (x, y);
    if state.tool == Tool::Picker && !erase {
        if let Some(color) = state.doc.picked_color(x, y) {
            state.color = color;
            state.tool = Tool::Pencil;
        }
        return;
    }
    if !state.doc.editable() {
        state.status = "Layer hidden, locked, or at 0% opacity".into();
        return;
    }
    let before = state.doc.clone();
    let tool = if erase { Tool::Eraser } else { state.tool };
    let erase = erase || tool == Tool::Eraser;
    if tool == Tool::Fill {
        fill(state, x, y, erase);
        state.remember(before);
    } else {
        state.stroke = Some(Stroke {
            before,
            start: (x, y),
            last: (x, y),
            erase,
            tool,
        });
        if matches!(tool, Tool::Pencil | Tool::Eraser) {
            dab(state, x, y, erase);
        }
    }
}

pub fn reducer(state: &mut AppState, action: Action) -> tui_dispatch::ReducerResult {
    if update(state, action) {
        tui_dispatch::ReducerResult::changed()
    } else {
        tui_dispatch::ReducerResult::unchanged()
    }
}

pub fn update(state: &mut AppState, action: Action) -> bool {
    // Modal input never changes the drawing underneath it.
    if state.modal()
        && !matches!(
            action,
            Action::Cancel
                | Action::Confirm
                | Action::Text(_)
                | Action::Backspace
                | Action::SizeField(_)
                | Action::SizeSelect(_)
                | Action::SizeValue(_)
                | Action::SizeCursorMove
                | Action::HelpToggle
                | Action::HelpPage(_)
                | Action::SaveProject
                | Action::OpenProject
                | Action::ExportPng
                | Action::NewOpen
                | Action::Notice(_)
                | Action::Quit
        )
    {
        return false;
    }
    match action {
        Action::StrokeBegin { x, y, erase } => {
            begin(state, x, y, erase);
            return true;
        }
        Action::StrokeMove { x, y } => {
            if state.doc.index(x, y).is_none() {
                return false;
            }
            let Some(stroke) = state.stroke.as_ref() else {
                return false;
            };
            let (last, tool, erase) = (stroke.last, stroke.tool, stroke.erase);
            if matches!(tool, Tool::Pencil | Tool::Eraser) {
                for (px, py) in line_points(last, (x, y)) {
                    dab(state, px, py, erase);
                }
            }
            state.stroke.as_mut().unwrap().last = (x, y);
            state.cursor = (x, y);
            return true;
        }
        Action::StrokeEnd => {
            let changed = state.stroke.is_some();
            finish(state);
            return changed;
        }
        Action::Cancel => {
            if let Some(stroke) = state.stroke.take() {
                state.doc = stroke.before;
            }
            state.help = false;
            state.rename = None;
            state.new_canvas = None;
            return true;
        }
        Action::CursorMove(..) | Action::Paint => {}
        _ => finish(state),
    }
    let before = state.doc.clone();
    let record_history = !matches!(action, Action::LayerSelect(_) | Action::LayerCycle(_));
    match action {
        Action::ToolSelect(tool) => state.tool = tool,
        Action::ColorSelect(color) if (color as usize) < PALETTE.len() => state.color = color,
        Action::ColorCycle(delta) => {
            state.color =
                (i16::from(state.color) + i16::from(delta)).rem_euclid(PALETTE.len() as i16) as u8
        }
        Action::ColorSwap => std::mem::swap(&mut state.color, &mut state.secondary),
        Action::BrushChange(delta) => {
            state.brush = (state.brush as i8 + delta).clamp(1, 4) as usize
        }
        Action::CursorMove(dx, dy) => {
            state.cursor.0 =
                (state.cursor.0 as i32 + dx).clamp(0, state.doc.width as i32 - 1) as usize;
            state.cursor.1 =
                (state.cursor.1 as i32 + dy).clamp(0, state.doc.height as i32 - 1) as usize;
            state.camera = state.cursor;
            if let Some(stroke) = state.stroke.as_mut() {
                stroke.last = state.cursor;
            }
        }
        Action::CameraPan(dx, dy) => {
            state.camera.0 =
                (state.camera.0 as i32 + dx).clamp(0, state.doc.width as i32 - 1) as usize;
            state.camera.1 =
                (state.camera.1 as i32 + dy).clamp(0, state.doc.height as i32 - 1) as usize;
        }
        Action::CameraCenter(x, y) => {
            state.camera = (x.min(state.doc.width - 1), y.min(state.doc.height - 1))
        }
        Action::ZoomCycle => state.zoom = (state.zoom + 1) % 4,
        Action::ZoomFit => state.zoom = 0,
        Action::LayersToggle => state.layers_visible = !state.layers_visible,
        Action::Paint => {
            if let Some(stroke) = state.stroke.as_mut() {
                stroke.last = state.cursor;
                finish(state);
            } else {
                begin(state, state.cursor.0, state.cursor.1, false);
                // Shapes use two Space presses: start, move cursor, finish.
                if !matches!(
                    state.tool,
                    Tool::Line | Tool::Rectangle | Tool::FilledRectangle
                ) {
                    finish(state);
                }
            }
            return true;
        }
        Action::LayerSelect(index) if index < state.doc.layers.len() => state.doc.active = index,
        Action::LayerCycle(delta) => {
            state.doc.active = (state.doc.active as i32 + i32::from(delta))
                .rem_euclid(state.doc.layers.len() as i32) as usize
        }
        Action::LayerAdd | Action::LayerDuplicate => {
            if state.doc.layers.len() >= MAX_LAYERS {
                state.status = "Maximum of 12 layers reached".into();
                return true;
            }
            let layer = if action == Action::LayerDuplicate {
                let mut layer = state.doc.layers[state.doc.active].clone();
                layer.name = format!("{} copy", layer.name.chars().take(19).collect::<String>());
                layer.locked = false;
                layer
            } else {
                Layer {
                    name: format!("Layer {}", state.doc.layers.len() + 1),
                    visible: true,
                    locked: false,
                    opacity: 100,
                    pixels: vec![None; state.doc.width * state.doc.height],
                }
            };
            state.doc.active += 1;
            state.doc.layers.insert(state.doc.active, layer);
        }
        Action::LayerDelete => {
            if state.doc.layers.len() == 1 {
                state.status = "Keep one layer; c clears its pixels".into();
                return true;
            }
            if state.doc.layers[state.doc.active].locked {
                state.status = "Unlock the layer before deleting it".into();
                return true;
            }
            state.doc.layers.remove(state.doc.active);
            state.doc.active = state.doc.active.min(state.doc.layers.len() - 1);
        }
        Action::LayerMove(delta) => {
            let index = (state.doc.active as i32 + i32::from(delta))
                .clamp(0, state.doc.layers.len() as i32 - 1) as usize;
            state.doc.layers.swap(state.doc.active, index);
            state.doc.active = index;
        }
        Action::LayerVisible => {
            let layer = &mut state.doc.layers[state.doc.active];
            layer.visible = !layer.visible;
        }
        Action::LayerLock => {
            let layer = &mut state.doc.layers[state.doc.active];
            layer.locked = !layer.locked;
        }
        Action::LayerOpacity => {
            let layer = &mut state.doc.layers[state.doc.active];
            if layer.locked {
                state.status = "Unlock the layer before changing opacity".into();
                return true;
            }
            layer.opacity = match layer.opacity {
                100 => 75,
                75 => 50,
                50 => 25,
                _ => 100,
            };
        }
        Action::LayerMerge => {
            let index = state.doc.active;
            if index == 0 {
                state.status = "No layer below this one".into();
                return true;
            }
            let top = &state.doc.layers[index];
            let bottom = &state.doc.layers[index - 1];
            if top.locked
                || bottom.locked
                || !top.visible
                || !bottom.visible
                || top.opacity != 100
                || bottom.opacity != 100
            {
                state.status = "Merge needs two visible, unlocked layers at 100% opacity".into();
                return true;
            }
            let top = state.doc.layers.remove(index);
            let bottom = &mut state.doc.layers[index - 1];
            for (dst, src) in bottom.pixels.iter_mut().zip(top.pixels) {
                if src.is_some() {
                    *dst = src;
                }
            }
            state.doc.active -= 1;
        }
        Action::LayerClear => {
            if state.doc.editable() {
                state.doc.layers[state.doc.active].pixels.fill(None);
            }
        }
        Action::RenameOpen => state.rename = Some(state.doc.layers[state.doc.active].name.clone()),
        Action::Text(c) => {
            if let Some(name) = &mut state.rename {
                if !c.is_control() && name.chars().count() < 24 {
                    name.push(c);
                }
            }
        }
        Action::Backspace => {
            if let Some(name) = &mut state.rename {
                name.pop();
            }
        }
        Action::Confirm => {
            if let Some(name) = state.rename.take() {
                if !name.trim().is_empty() {
                    state.doc.layers[state.doc.active].name = name.trim().into();
                }
            }
            if let Some(form) = &mut state.new_canvas {
                match form.dimensions() {
                    Ok((w, h)) => {
                        state.doc = Document::new(w, h);
                        state.cursor = (w / 2, h / 2);
                        state.camera = state.cursor;
                        state.zoom = 0;
                        state.new_canvas = None;
                        state.status = "New image · u undo".into();
                    }
                    Err((field, error)) => {
                        form.field = field;
                        form.replace = true;
                        form.error = Some(error);
                    }
                }
            }
        }
        Action::Undo => {
            if let Some(doc) = state.undo.pop() {
                state.redo.push(std::mem::replace(&mut state.doc, doc));
                state.status = "Undone".into();
            }
            state.cursor.0 = state.cursor.0.min(state.doc.width - 1);
            state.cursor.1 = state.cursor.1.min(state.doc.height - 1);
            state.camera = state.cursor;
            return true;
        }
        Action::Redo => {
            if let Some(doc) = state.redo.pop() {
                state.undo.push(std::mem::replace(&mut state.doc, doc));
                state.status = "Redone".into();
            }
            state.cursor.0 = state.cursor.0.min(state.doc.width - 1);
            state.cursor.1 = state.cursor.1.min(state.doc.height - 1);
            state.camera = state.cursor;
            return true;
        }
        Action::NewOpen => {
            state.help = false;
            state.new_canvas = Some(NewCanvasForm::new(&state.doc));
        }
        Action::SizeField(delta) => {
            if let Some(form) = &mut state.new_canvas {
                form.field = (form.field as i8 + delta).rem_euclid(2) as usize;
                form.replace = true;
            }
        }
        Action::SizeSelect(field) if field < 2 => {
            if let Some(form) = &mut state.new_canvas {
                form.field = field;
                form.replace = true;
            }
        }
        Action::SizeValue(value) => {
            if let Some(form) = &mut state.new_canvas {
                if value.len() <= 3 && value.bytes().all(|c| c.is_ascii_digit()) {
                    form.values[form.field] = value;
                    form.replace = false;
                    form.error = None;
                }
            }
        }
        Action::SizeCursorMove => {
            if let Some(form) = &mut state.new_canvas {
                form.replace = false;
            }
        }
        Action::HelpToggle => {
            state.help = !state.help;
            state.help_page = 0;
        }
        Action::HelpPage(delta) => {
            state.help_page = (state.help_page as i8 + delta).rem_euclid(3) as usize
        }
        Action::ProjectLoad(json) => match Document::from_json(&json) {
            Ok(doc) => {
                state.doc = doc;
                state.cursor = (state.doc.width / 2, state.doc.height / 2);
                state.camera = state.cursor;
                state.status = "Project opened · u undo".into();
            }
            Err(error) => {
                state.status = error;
                return true;
            }
        },
        Action::Notice(message) => state.status = message,
        Action::SaveProject => state.status = "Saving project…".into(),
        Action::OpenProject => {
            state.help = false;
            state.status = "Choose a .pixel.json project".into();
        }
        Action::ExportPng => state.status = "Exporting transparent PNG…".into(),
        Action::Quit => return false,
        _ => return false,
    }
    // Selecting a layer isn't an edit and must not consume history or clear redo.
    if record_history {
        state.remember(before);
    }
    true
}
