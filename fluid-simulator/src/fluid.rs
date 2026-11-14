use crate::parameters::Parameters;

const MAX_DIFFUSION_ITERATIONS: usize = 20;
const PRESSURE_ITERATIONS: usize = 12;

/// Cell-centered velocity and RGB dye, with a one-cell closed boundary.
/// Velocities are measured in grid cells per second.
#[derive(Clone, Debug)]
pub struct Fluid {
    pub width: usize,
    pub height: usize,
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub dye: [Vec<f32>; 3],
    scratch: Vec<f32>,
    u0: Vec<f32>,
    v0: Vec<f32>,
    pressure: Vec<f32>,
    divergence: Vec<f32>,
    curl: Vec<f32>,
}

impl Fluid {
    pub fn new(width: usize, height: usize) -> Self {
        let width = width.clamp(8, 1024);
        let height = height.clamp(8, 768);
        let n = (width + 2) * (height + 2);
        Self {
            width,
            height,
            u: vec![0.; n],
            v: vec![0.; n],
            dye: std::array::from_fn(|_| vec![0.; n]),
            scratch: vec![0.; n],
            u0: vec![0.; n],
            v0: vec![0.; n],
            pressure: vec![0.; n],
            divergence: vec![0.; n],
            curl: vec![0.; n],
        }
    }

    pub fn index(&self, x: usize, y: usize) -> usize {
        y * (self.width + 2) + x
    }

    /// Keep existing cells at the same world coordinates; new space starts empty.
    pub fn resize(&mut self, width: usize, height: usize) -> bool {
        let width = width.clamp(8, 1024);
        let height = height.clamp(8, 768);
        if (width, height) == (self.width, self.height) {
            return false;
        }
        let mut next = Self::new(width, height);
        for y in 1..=self.height.min(height) {
            let count = self.width.min(width);
            let old = self.index(1, y)..self.index(1, y) + count;
            let new = next.index(1, y)..next.index(1, y) + count;
            next.u[new.clone()].copy_from_slice(&self.u[old.clone()]);
            next.v[new.clone()].copy_from_slice(&self.v[old.clone()]);
            for channel in 0..3 {
                next.dye[channel][new.clone()].copy_from_slice(&self.dye[channel][old.clone()]);
            }
        }
        boundary(width, height, 1, &mut next.u);
        boundary(width, height, 2, &mut next.v);
        for dye in &mut next.dye {
            boundary(width, height, 0, dye);
        }
        *self = next;
        true
    }

    pub fn clear(&mut self) {
        self.u.fill(0.);
        self.v.fill(0.);
        for dye in &mut self.dye {
            dye.fill(0.);
        }
    }

    pub fn splat(
        &mut self,
        position: (f32, f32),
        velocity: (f32, f32),
        color: [f32; 3],
        amount: f32,
        radius: f32,
    ) {
        let (cx, cy) = position;
        let radius = radius.max(0.5);
        let reach = radius.ceil() as usize * 2;
        for y in (cy.max(1.) as usize).saturating_sub(reach).max(1)
            ..=(cy.max(1.) as usize + reach).min(self.height)
        {
            for x in (cx.max(1.) as usize).saturating_sub(reach).max(1)
                ..=(cx.max(1.) as usize + reach).min(self.width)
            {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / radius.powi(2);
                if d > 4. {
                    continue;
                }
                let weight = (-d * 2.).exp();
                let i = self.index(x, y);
                self.u[i] = (self.u[i] + velocity.0 * weight).clamp(-200., 200.);
                self.v[i] = (self.v[i] + velocity.1 * weight).clamp(-200., 200.);
                for (channel, value) in self.dye.iter_mut().zip(color) {
                    channel[i] = (channel[i] + value * amount * weight).min(24.);
                }
            }
        }
    }

    pub fn step(&mut self, dt: f32, p: &Parameters) {
        let w = self.width;
        let h = self.height;
        let stride = w + 2;
        for y in 1..=h {
            for x in 1..=w {
                let i = self.index(x, y);
                let density = self.dye.iter().map(|c| c[i]).sum::<f32>() / 3.;
                self.v[i] -= p.buoyancy * density * dt * 12.;
            }
        }
        // Read a consistent velocity field: calculating curl while applying
        // buoyancy mixes old and new neighbors and introduces a scan direction.
        boundary(w, h, 1, &mut self.u);
        boundary(w, h, 2, &mut self.v);
        for y in 1..=h {
            for x in 1..=w {
                let i = y * stride + x;
                self.curl[i] =
                    0.5 * (self.v[i + 1] - self.v[i - 1] - self.u[i + stride] + self.u[i - stride]);
            }
        }
        for y in 2..h {
            for x in 2..w {
                let i = self.index(x, y);
                let gx = (self.curl[i + 1].abs() - self.curl[i - 1].abs()) * 0.5;
                let gy = (self.curl[i + stride].abs() - self.curl[i - stride].abs()) * 0.5;
                let norm = (gx * gx + gy * gy).sqrt() + 1e-5;
                let force = p.vorticity * 0.15 * self.curl[i] * dt;
                self.u[i] = (self.u[i] + gy / norm * force).clamp(-200., 200.);
                self.v[i] = (self.v[i] - gx / norm * force).clamp(-200., 200.);
            }
        }
        self.u0.copy_from_slice(&self.u);
        self.v0.copy_from_slice(&self.v);
        // Cell size stays fixed as the tank grows; window size must not change
        // the viscosity or diffusion experienced by an existing patch of dye.
        let scale = 128.;
        diffuse(
            w,
            h,
            1,
            &mut self.u,
            &self.u0,
            dt * p.viscosity * scale * scale,
        );
        diffuse(
            w,
            h,
            2,
            &mut self.v,
            &self.v0,
            dt * p.viscosity * scale * scale,
        );
        project(
            w,
            h,
            &mut self.u,
            &mut self.v,
            &mut self.pressure,
            &mut self.divergence,
        );
        std::mem::swap(&mut self.u, &mut self.u0);
        std::mem::swap(&mut self.v, &mut self.v0);
        advect(
            w,
            h,
            [1, 2],
            [&mut self.u, &mut self.v],
            [&self.u0, &self.v0],
            (&self.u0, &self.v0),
            dt,
            1.,
        );
        project(
            w,
            h,
            &mut self.u,
            &mut self.v,
            &mut self.pressure,
            &mut self.divergence,
        );
        // Reuse the now idle velocity buffers for dye. All three colors share
        // one backtrace and interpolation stencil instead of tracing three times.
        for (dye, source) in
            self.dye
                .iter_mut()
                .zip([&mut self.scratch, &mut self.u0, &mut self.v0])
        {
            source.copy_from_slice(dye);
            diffuse(w, h, 0, dye, source, dt * p.diffusion * scale * scale);
            std::mem::swap(dye, source);
        }
        let [red, green, blue] = &mut self.dye;
        advect(
            w,
            h,
            [0; 3],
            [red, green, blue],
            [&self.scratch, &self.u0, &self.v0],
            (&self.u, &self.v),
            dt,
            (-p.fade * dt).exp(),
        );
    }
}

fn boundary(w: usize, h: usize, kind: u8, field: &mut [f32]) {
    let s = w + 2;
    for y in 1..=h {
        field[y * s] = field[y * s + 1] * if kind == 1 { -1. } else { 1. };
        field[y * s + w + 1] = field[y * s + w] * if kind == 1 { -1. } else { 1. };
    }
    for x in 1..=w {
        field[x] = field[s + x] * if kind == 2 { -1. } else { 1. };
        field[(h + 1) * s + x] = field[h * s + x] * if kind == 2 { -1. } else { 1. };
    }
    for (corner, a, b) in [
        (0, 1, s),
        (w + 1, w, s + w + 1),
        ((h + 1) * s, h * s, (h + 1) * s + 1),
        ((h + 2) * s - 1, (h + 2) * s - 2, (h + 1) * s - 1),
    ] {
        field[corner] = (field[a] + field[b]) * 0.5;
    }
}

fn diffuse(w: usize, h: usize, kind: u8, field: &mut [f32], source: &[f32], a: f32) {
    if a == 0. {
        field.copy_from_slice(source);
        boundary(w, h, kind, field);
        return;
    }
    let s = w + 2;
    let inverse = 1. / (1. + 4. * a);
    // The implicit solve contracts by at most q each pass. Small physical
    // diffusion coefficients need only a few passes for 1e-6 relative error.
    let q = 4. * a * inverse;
    let iterations = ((1e-6_f32.ln() / q.ln()).ceil() as usize).clamp(2, MAX_DIFFUSION_ITERATIONS);
    for _ in 0..iterations {
        for y in 1..=h {
            for x in 1..=w {
                let i = y * s + x;
                field[i] = (source[i]
                    + a * (field[i - 1] + field[i + 1] + field[i - s] + field[i + s]))
                    * inverse;
            }
        }
        boundary(w, h, kind, field);
    }
}

pub(crate) fn project(
    w: usize,
    h: usize,
    u: &mut [f32],
    v: &mut [f32],
    pressure: &mut [f32],
    div: &mut [f32],
) {
    let s = w + 2;
    pressure.fill(0.);
    for y in 1..=h {
        for x in 1..=w {
            let i = y * s + x;
            div[i] = -0.5 * (u[i + 1] - u[i - 1] + v[i + s] - v[i - s]);
        }
    }
    boundary(w, h, 0, div);
    // Red/black SOR removes the serial left-neighbor dependency within each
    // sweep and converges faster than the original 20 Gauss-Seidel passes.
    for _ in 0..PRESSURE_ITERATIONS {
        for parity in 0..2 {
            for y in 1..=h {
                for x in (1 + ((y + parity) & 1)..=w).step_by(2) {
                    let i = y * s + x;
                    let target = (div[i]
                        + pressure[i - 1]
                        + pressure[i + 1]
                        + pressure[i - s]
                        + pressure[i + s])
                        * 0.25;
                    pressure[i] += 1.6 * (target - pressure[i]);
                }
            }
            boundary(w, h, 0, pressure);
        }
    }
    // Smooth the alternating red/black residual before taking its gradient.
    for _ in 0..2 {
        for y in 1..=h {
            for x in 1..=w {
                let i = y * s + x;
                pressure[i] = (div[i]
                    + pressure[i - 1]
                    + pressure[i + 1]
                    + pressure[i - s]
                    + pressure[i + s])
                    * 0.25;
            }
        }
        boundary(w, h, 0, pressure);
    }
    for y in 1..=h {
        for x in 1..=w {
            let i = y * s + x;
            u[i] -= 0.5 * (pressure[i + 1] - pressure[i - 1]);
            v[i] -= 0.5 * (pressure[i + s] - pressure[i - s]);
        }
    }
    boundary(w, h, 1, u);
    boundary(w, h, 2, v);
}

#[allow(clippy::too_many_arguments)]
fn advect<const N: usize>(
    w: usize,
    h: usize,
    kinds: [u8; N],
    fields: [&mut [f32]; N],
    sources: [&[f32]; N],
    velocity: (&[f32], &[f32]),
    dt: f32,
    fade: f32,
) {
    let s = w + 2;
    for y in 1..=h {
        for x in 1..=w {
            let i = y * s + x;
            let px = (x as f32 - dt * velocity.0[i]).clamp(0.5, w as f32 + 0.5);
            let py = (y as f32 - dt * velocity.1[i]).clamp(0.5, h as f32 + 0.5);
            let ix = px as usize;
            let iy = py as usize;
            let fx = px - ix as f32;
            let fy = py - iy as f32;
            let j = iy * s + ix;
            for c in 0..N {
                let source = sources[c];
                let top = source[j] + fx * (source[j + 1] - source[j]);
                let bottom = source[j + s] + fx * (source[j + s + 1] - source[j + s]);
                let value = (top + fy * (bottom - top)) * fade;
                fields[c][i] = if kinds[c] == 0 {
                    value.clamp(0., 24.)
                } else {
                    value.clamp(-200., 200.)
                };
            }
        }
    }
    for (kind, field) in kinds.into_iter().zip(fields) {
        boundary(w, h, kind, field);
    }
}

#[cfg(test)]
mod solver_tests {
    use super::*;

    fn residual(w: usize, h: usize, pressure: &[f32], div: &[f32]) -> f32 {
        let s = w + 2;
        let mut squared = 0.;
        for y in 1..=h {
            for x in 1..=w {
                let i = y * s + x;
                squared += (4. * pressure[i]
                    - pressure[i - 1]
                    - pressure[i + 1]
                    - pressure[i - s]
                    - pressure[i + s]
                    - div[i])
                    .powi(2);
            }
        }
        squared.sqrt()
    }

    #[test]
    fn pressure_accuracy_matches_or_beats_original_twenty_pass_solve() {
        for (w, h) in [(32, 24), (96, 64), (283, 137)] {
            for wall in [false, true] {
                let mut f = Fluid::new(w, h);
                let x = if wall { 2. } else { w as f32 * 0.4 };
                f.splat((x, h as f32 * 0.5), (45., -30.), [1.; 3], 4., 3.);
                f.splat(
                    (w as f32 * 0.7, h as f32 * 0.6),
                    (-15., 20.),
                    [1.; 3],
                    2.,
                    5.,
                );
                boundary(w, h, 1, &mut f.u);
                boundary(w, h, 2, &mut f.v);
                project(w, h, &mut f.u, &mut f.v, &mut f.pressure, &mut f.divergence);
                let mut original = vec![0.; f.u.len()];
                let s = w + 2;
                for _ in 0..20 {
                    for y in 1..=h {
                        for x in 1..=w {
                            let i = y * s + x;
                            original[i] = (f.divergence[i]
                                + original[i - 1]
                                + original[i + 1]
                                + original[i - s]
                                + original[i + s])
                                * 0.25;
                        }
                    }
                    boundary(w, h, 0, &mut original);
                }
                let before = residual(w, h, &vec![0.; f.u.len()], &f.divergence);
                let old = residual(w, h, &original, &f.divergence);
                let new = residual(w, h, &f.pressure, &f.divergence);
                assert!(
                    new <= old * 1.02 + before * 0.001,
                    "{w}x{h}, wall={wall}: new residual {new}, original {old}"
                );
            }
        }
    }

    #[test]
    fn adaptive_diffusion_matches_twenty_pass_reference() {
        let (w, h) = (32, 24);
        let mut f = Fluid::new(w, h);
        f.splat((2., 12.), (30., -20.), [1.; 3], 4., 3.);
        for a in [0., 0.005461333, 0.027306665, 5.461333] {
            for kind in 0..3 {
                let source = if kind == 0 { &f.dye[0] } else { &f.u };
                let mut actual = source.clone();
                let mut expected = source.clone();
                diffuse(w, h, kind, &mut actual, source, a);
                let s = w + 2;
                for _ in 0..20 {
                    for y in 1..=h {
                        for x in 1..=w {
                            let i = y * s + x;
                            expected[i] = (source[i]
                                + a * (expected[i - 1]
                                    + expected[i + 1]
                                    + expected[i - s]
                                    + expected[i + s]))
                                / (1. + 4. * a);
                        }
                    }
                    boundary(w, h, kind, &mut expected);
                }
                let error = actual
                    .iter()
                    .zip(expected)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f32::max);
                assert!(error < 1e-4, "a={a}, kind={kind}, error={error}");
            }
        }
    }
}
