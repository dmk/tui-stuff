//! Bilinear dye reconstruction on a fixed square-pixel lattice.
use crate::fluid::Fluid;
use ratatui::{buffer::Cell, style::Color};
use std::sync::OnceLock;

const BASE: [f32; 3] = [23., 24., 31.];
const TONE_STEPS: usize = 16384;

fn tones() -> &'static [[u8; 3]] {
    static TABLE: OnceLock<Vec<[u8; 3]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=TONE_STEPS)
            .map(|i| {
                let value = 1. - (-(i as f32 / TONE_STEPS as f32) * 24. * 0.8).exp();
                BASE.map(|base| (base + (255. - base) * value).round() as u8)
            })
            .collect()
    })
}

pub(crate) fn sample(fluid: &Fluid, x: f32, y: f32) -> [u8; 3] {
    // Clamp to interior cells so a freshly painted wall doesn't sample stale
    // ghost cells. Fractional positions avoid nearest-cell stair steps.
    let x = x.clamp(1., fluid.width as f32);
    let y = y.clamp(1., fluid.height as f32);
    let ix = x as usize;
    let iy = y as usize;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let stride = fluid.width + 2;
    let i = fluid.index(ix, iy);
    let table = tones();
    std::array::from_fn(|c| {
        let dye = &fluid.dye[c];
        let top = dye[i] + fx * (dye[i + 1] - dye[i]);
        let bottom = dye[i + stride] + fx * (dye[i + stride + 1] - dye[i + stride]);
        let density = (top + fy * (bottom - top)).clamp(0., 24.);
        table[(density * (TONE_STEPS as f32 / 24.)).round() as usize][c]
    })
}

/// Each terminal cell holds two square pixels: one full column wide and
/// one half-row high. Never subdivide the column into narrow quadrants.
pub(crate) fn paint(cell: &mut Cell, [top, bottom]: [[u8; 3]; 2]) {
    let rgb = |[r, g, b]: [u8; 3]| Color::Rgb(r, g, b);
    // Flat areas use spaces to avoid unnecessary block-glyph seams.
    cell.set_char(if top == bottom { ' ' } else { '▀' })
        .set_fg(rgb(top))
        .set_bg(rgb(bottom));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_sampling_interpolates_density_and_clamps_walls() {
        let mut f = Fluid::new(8, 8);
        for y in 1..=8 {
            for x in 1..=8 {
                let i = f.index(x, y);
                f.dye[0][i] = (x + y) as f32 * 0.1;
            }
        }
        let actual = sample(&f, 3.5, 4.5);
        let expected = (23. + 232. * (1. - (-0.8_f32 * 0.8).exp())).round() as u8;
        assert!((actual[0] as i16 - expected as i16).abs() <= 1);
        assert!(sample(&f, 3., 4.)[0] < actual[0]);
        assert!(sample(&f, 4., 5.)[0] > actual[0]);
        assert_eq!(sample(&f, -10., 20.), sample(&f, 1., 8.));
        assert_eq!(&actual[1..], &[24, 31]);
    }
}
