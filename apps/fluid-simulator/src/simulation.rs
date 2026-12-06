use crate::state::*;

impl AppState {
    /// Advance a fixed interval directly, outside action dispatch. Callers use
    /// 1/60 s interactively and 1/30 s for captures and manual frame stepping.
    pub fn simulate(&mut self, seconds: f32) -> bool {
        if self.paused
            || self.settings.is_some()
            || self.help
            || !seconds.is_finite()
            || seconds <= 0.
        {
            return false;
        }
        self.advance(seconds.min(1. / 30.));
        true
    }

    pub(crate) fn advance(&mut self, seconds: f32) {
        let substeps = (seconds * 60.).ceil().max(1.) as usize;
        let dt = self.parameters.speed * seconds / substeps as f32;
        for _ in 0..substeps {
            self.time += dt;
            if self.emitters {
                emit(self, dt);
            }
            self.step_fluid(dt);
        }
        self.steps += 1;
    }
}

fn emit(s: &mut AppState, dt: f32) {
    let w = s.fluid.width as f32;
    let h = s.fluid.height as f32;
    let t = s.time;
    let amount = s.parameters.dye * dt * 3.;
    let radius = s.parameters.radius;
    let force = s.parameters.force * dt * 4.;
    match s.preset {
        Preset::Ink => {
            for (x, phase, color) in [(0.28, 0., 0), (0.72, 2.4, 1), (0.5, 4.7, 2)] {
                s.splat(
                    (w * x + (t * 0.9 + phase).sin() * w * 0.07, h * 0.78),
                    ((t * 1.3 + phase).sin() * force, -force * 2.),
                    COLORS[color],
                    amount,
                    radius,
                );
            }
        }
        Preset::Smoke => {
            for (x, color) in [(0.4, 2), (0.6, 3)] {
                s.splat(
                    (w * x + t.sin() * 3., h * 0.85),
                    ((t * 1.8).sin() * force, -force * 2.),
                    COLORS[color],
                    amount,
                    radius,
                );
            }
        }
        Preset::Whirlpool => {
            for (phase, color) in [(0., 0), (std::f32::consts::PI, 4)] {
                let angle = t * 0.8 + phase;
                s.splat(
                    (
                        w * 0.5 + angle.cos() * h * 0.25,
                        h * 0.5 + angle.sin() * h * 0.25,
                    ),
                    (-angle.sin() * force * 3., angle.cos() * force * 3.),
                    COLORS[color],
                    amount,
                    radius,
                );
            }
        }
    }
}
