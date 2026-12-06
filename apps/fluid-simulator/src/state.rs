use crate::fluid::Fluid;
use tui_dispatch::debug::{DebugSection, DebugState};

// Preserve the original 120×42 preview's fit scale in every viewport.
// One terminal column and one half-row have the same physical cell scale.
pub const CELL_ZOOM: f32 = 0.85;

pub const COLORS: [[f32; 3]; 5] = [
    [0.28, 0.88, 0.79],
    [0.95, 0.36, 0.48],
    [0.47, 0.48, 0.98],
    [1., 0.68, 0.28],
    [0.86, 0.52, 0.91],
];
pub const COLOR_NAMES: [&str; 5] = ["jade", "coral", "iris", "amber", "orchid"];

pub use crate::parameters::Parameters;

pub struct Field {
    pub label: &'static str,
    pub hint: &'static str,
    pub min: f32,
    pub max: f32,
}
pub const FIELDS: [Field; 9] = [
    Field {
        label: "Viscosity",
        hint: "0–0.01 · resistance to flow",
        min: 0.,
        max: 0.01,
    },
    Field {
        label: "Diffusion",
        hint: "0–0.01 · dye spreading",
        min: 0.,
        max: 0.01,
    },
    Field {
        label: "Vorticity",
        hint: "0–40 · curl & small eddies",
        min: 0.,
        max: 40.,
    },
    Field {
        label: "Buoyancy",
        hint: "−3–3 · rising / sinking dye",
        min: -3.,
        max: 3.,
    },
    Field {
        label: "Fade",
        hint: "0–3 /s · dye dissipation",
        min: 0.,
        max: 3.,
    },
    Field {
        label: "Force",
        hint: "0–200 · stirring strength",
        min: 0.,
        max: 200.,
    },
    Field {
        label: "Dye",
        hint: "0–12 · ink per brush stroke",
        min: 0.,
        max: 12.,
    },
    Field {
        label: "Radius",
        hint: "1–12 cells · brush size",
        min: 1.,
        max: 12.,
    },
    Field {
        label: "Time scale",
        hint: "0.1–2 · simulation speed",
        min: 0.1,
        max: 2.,
    },
];

#[derive(Clone, Debug)]
pub struct SettingsForm {
    pub values: [String; 9],
    pub field: usize,
    pub replace: bool,
    pub error: Option<String>,
}
impl SettingsForm {
    pub fn new(p: &Parameters) -> Self {
        Self {
            values: p.values().map(|v| v.to_string()),
            field: 0,
            replace: true,
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Preset {
    Ink,
    Smoke,
    Whirlpool,
}
impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ink => "ink garden",
            Self::Smoke => "smoke",
            Self::Whirlpool => "whirlpool",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Ink => Self::Smoke,
            Self::Smoke => Self::Whirlpool,
            Self::Whirlpool => Self::Ink,
        }
    }
    pub fn parameters(self) -> Parameters {
        match self {
            Self::Ink => Parameters::default(),
            Self::Smoke => Parameters {
                viscosity: 0.00004,
                diffusion: 0.0001,
                vorticity: 28.,
                buoyancy: 2.2,
                fade: 0.35,
                ..Parameters::default()
            },
            Self::Whirlpool => Parameters {
                viscosity: 0.00002,
                vorticity: 8.,
                buoyancy: 0.,
                fade: 0.08,
                ..Parameters::default()
            },
        }
    }
}

#[derive(Debug)]
pub struct AppState {
    /// CPU simulation, or the initial CPU checkpoint/dimensions in GPU mode.
    /// GPU fields remain on the device; this is not a live GPU mirror.
    pub fluid: Fluid,
    #[cfg(feature = "gpu")]
    pub gpu: Option<crate::gpu::GpuFluid>,
    #[cfg(feature = "gpu")]
    pub gpu_frame_dirty: bool,
    pub parameters: Parameters,
    pub preset: Preset,
    pub paused: bool,
    pub emitters: bool,
    pub settings: Option<SettingsForm>,
    pub help: bool,
    pub color: usize,
    pub cursor: (f32, f32),
    pub cursor_visible: bool,
    pub stroke: Option<(f32, f32)>,
    pub time: f32,
    pub steps: u64,
}
impl Default for AppState {
    fn default() -> Self {
        Self {
            fluid: Fluid::new(128, 80),
            #[cfg(feature = "gpu")]
            gpu: None,
            #[cfg(feature = "gpu")]
            gpu_frame_dirty: true,
            parameters: Parameters::default(),
            preset: Preset::Ink,
            paused: false,
            emitters: true,
            settings: None,
            help: false,
            color: 0,
            cursor: (64., 40.),
            cursor_visible: false,
            stroke: None,
            time: 0.,
            steps: 0,
        }
    }
}
impl DebugState for AppState {
    fn debug_sections(&self) -> Vec<DebugSection> {
        vec![DebugSection::new("Fluid")
            .entry(
                "grid",
                format!("{} × {}", self.fluid.width, self.fluid.height),
            )
            .entry("backend", self.backend_name())
            .entry("steps", self.steps.to_string())
            .entry("preset", self.preset.name())
            .entry("parameters", format!("{:?}", self.parameters))]
    }
}

impl AppState {
    pub fn backend_name(&self) -> &str {
        #[cfg(feature = "gpu")]
        if self.gpu.is_some() {
            return "gpu";
        }
        "cpu"
    }
    #[cfg(feature = "gpu")]
    pub async fn enable_gpu(&mut self) -> Result<(), String> {
        let mut gpu = crate::gpu::GpuFluid::new(self.fluid.width, self.fluid.height).await?;
        gpu.upload(&self.fluid);
        self.gpu = Some(gpu);
        self.gpu_frame_dirty = true;
        Ok(())
    }
    pub(crate) fn resize_fluid(&mut self, width: usize, height: usize) -> bool {
        let changed = self.fluid.resize(width, height);
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            gpu.resize(width, height);
            self.gpu_frame_dirty |= changed;
        }
        changed
    }
    pub(crate) fn clear_fluid(&mut self) {
        self.fluid.clear();
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            gpu.clear();
            self.gpu_frame_dirty = true;
        }
    }
    pub(crate) fn splat(
        &mut self,
        position: (f32, f32),
        velocity: (f32, f32),
        color: [f32; 3],
        amount: f32,
        radius: f32,
    ) {
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            gpu.splat(position, velocity, color, amount, radius);
            self.gpu_frame_dirty = true;
            return;
        }
        self.fluid.splat(position, velocity, color, amount, radius);
    }
    pub(crate) fn step_fluid(&mut self, dt: f32) {
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &mut self.gpu {
            gpu.step(dt, &self.parameters);
            self.gpu_frame_dirty = true;
            return;
        }
        self.fluid.step(dt, &self.parameters);
    }
    /// Collect completed display pixels without blocking simulation or input.
    #[cfg(feature = "gpu")]
    pub fn update_gpu_display(&mut self, columns: u16, rows: u16) -> Result<bool, String> {
        let Some(gpu) = &mut self.gpu else {
            return Ok(false);
        };
        let ready = gpu.poll_frame()?;
        if columns > 0 && rows > 0 {
            if gpu
                .frame()
                .is_some_and(|f| f.width != u32::from(columns) || f.height != u32::from(rows) * 2)
            {
                self.gpu_frame_dirty = true;
            }
            if self.gpu_frame_dirty
                && gpu.request_frame(u32::from(columns), u32::from(rows) * 2, CELL_ZOOM)?
            {
                self.gpu_frame_dirty = false;
            }
        }
        Ok(ready)
    }
}
