//! Shared numerical settings, independent of terminal and browser hosts.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameters {
    pub viscosity: f32,
    pub diffusion: f32,
    pub vorticity: f32,
    pub buoyancy: f32,
    pub fade: f32,
    pub force: f32,
    pub dye: f32,
    pub radius: f32,
    pub speed: f32,
}
impl Default for Parameters {
    fn default() -> Self {
        Self {
            viscosity: 0.0001,
            diffusion: 0.00002,
            vorticity: 18.,
            buoyancy: 0.8,
            fade: 0.18,
            force: 55.,
            dye: 4.,
            radius: 3.,
            speed: 1.,
        }
    }
}
impl Parameters {
    pub fn values(&self) -> [f32; 9] {
        [
            self.viscosity,
            self.diffusion,
            self.vorticity,
            self.buoyancy,
            self.fade,
            self.force,
            self.dye,
            self.radius,
            self.speed,
        ]
    }
    pub fn from_values(v: [f32; 9]) -> Self {
        Self {
            viscosity: v[0],
            diffusion: v[1],
            vorticity: v[2],
            buoyancy: v[3],
            fade: v[4],
            force: v[5],
            dye: v[6],
            radius: v[7],
            speed: v[8],
        }
    }
}
