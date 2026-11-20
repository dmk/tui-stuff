use ratatui::{buffer::Buffer, style::Color};
use std::{io::Write, path::Path};

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn color(c: Color, bg: bool) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset if bg => "#13151a".into(),
        Color::Black => "#000000".into(),
        _ => "#dedede".into(),
    }
}
fn stroke(ch: &str, x: u16, y: u16) -> Option<String> {
    let (x, y) = (x as i32 * 10, y as i32 * 20);
    Some(match ch {
        "─" => format!("M {x} {} L {} {}", y + 10, x + 10, y + 10),
        "│" => format!("M {} {y} L {} {}", x + 5, x + 5, y + 20),
        "╵" => format!("M {} {y} L {} {}", x + 5, x + 5, y + 10),
        "╭" => format!(
            "M {} {} L {} {} Q {} {} {} {} L {} {}",
            x + 5,
            y + 20,
            x + 5,
            y + 14,
            x + 5,
            y + 10,
            x + 9,
            y + 10,
            x + 10,
            y + 10
        ),
        "╮" => format!(
            "M {x} {} L {} {} Q {} {} {} {} L {} {}",
            y + 10,
            x + 1,
            y + 10,
            x + 5,
            y + 10,
            x + 5,
            y + 14,
            x + 5,
            y + 20
        ),
        "╰" => format!(
            "M {} {y} L {} {} Q {} {} {} {} L {} {}",
            x + 5,
            x + 5,
            y + 6,
            x + 5,
            y + 10,
            x + 9,
            y + 10,
            x + 10,
            y + 10
        ),
        "╯" => format!(
            "M {x} {} L {} {} Q {} {} {} {} L {} {y}",
            y + 10,
            x + 1,
            y + 10,
            x + 5,
            y + 10,
            x + 5,
            y + 6,
            x + 5
        ),
        "╱" => format!("M {x} {} L {} {y}", y + 20, x + 10),
        "╲" => format!("M {x} {y} L {} {}", x + 10, y + 20),
        _ => return None,
    })
}
pub fn svg(buffer: &Buffer, path: &Path) -> std::io::Result<()> {
    let area = buffer.area;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(file,"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\"><rect width=\"100%\" height=\"100%\" fill=\"#13151a\"/><g font-family=\"Menlo,DejaVu Sans Mono,monospace\" font-size=\"15\">",area.width*10,area.height*20,area.width*10,area.height*20)?;
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buffer[(area.x + x, area.y + y)];
            writeln!(
                file,
                "<rect x=\"{}\" y=\"{}\" width=\"10\" height=\"20\" fill=\"{}\"/>",
                x * 10,
                y * 20,
                color(cell.bg, true)
            )?;
            let quarter = match cell.symbol() {
                "▘" => 1,
                "▝" => 2,
                "▀" => 3,
                "▖" => 4,
                "▌" => 5,
                "▞" => 6,
                "▛" => 7,
                "▗" => 8,
                "▚" => 9,
                "▐" => 10,
                "▜" => 11,
                "▄" => 12,
                "▙" => 13,
                "▟" => 14,
                "█" => 15,
                _ => 0,
            };
            if quarter != 0 {
                for bit in 0..4 {
                    if quarter & (1 << bit) != 0 {
                        writeln!(
                            file,
                            "<rect x=\"{}\" y=\"{}\" width=\"5\" height=\"10\" fill=\"{}\"/>",
                            x * 10 + (bit % 2) * 5,
                            y * 20 + (bit / 2) * 10,
                            color(cell.fg, false)
                        )?;
                    }
                }
            } else if matches!(cell.symbol(), "▔" | "▁" | "▏" | "▕") {
                let (ox, oy, w, h) = match cell.symbol() {
                    "▔" => (0., 0., 10., 2.5),
                    "▁" => (0., 17.5, 10., 2.5),
                    "▏" => (0., 0., 1.25, 20.),
                    _ => (8.75, 0., 1.25, 20.),
                };
                writeln!(
                    file,
                    "<rect x=\"{}\" y=\"{}\" width=\"{w}\" height=\"{h}\" fill=\"{}\"/>",
                    x as f32 * 10. + ox,
                    y as f32 * 20. + oy,
                    color(cell.fg, false)
                )?;
            } else if let Some(path) = stroke(cell.symbol(), x, y) {
                writeln!(file,"<path d=\"{path}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",color(cell.fg,false))?;
            } else if cell.symbol() != " " {
                writeln!(
                    file,
                    "<text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>",
                    x * 10,
                    y * 20 + 16,
                    color(cell.fg, false),
                    escape(cell.symbol())
                )?;
            }
        }
    }
    writeln!(file, "</g></svg>")?;
    file.flush()
}

pub fn save_patch(
    patch: &crate::model::Patch,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    patch.validate()?;
    let data = serde_json::to_vec_pretty(patch)?;
    let temporary = path.with_extension("patch.json.tmp");
    let mut f = std::fs::File::create(&temporary)?;
    f.write_all(&data)?;
    f.sync_all()?;
    std::fs::rename(temporary, path)?;
    Ok(())
}
