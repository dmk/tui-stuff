//! Portable GPU solver. No terminal, window, blocking executor, or native-only
//! GPU features are required. Await `GpuFluid::new` from the browser event loop.
use crate::{fluid::Fluid, parameters::Parameters};
use bytemuck::{Pod, Zeroable};
use std::{
    num::NonZeroU64,
    sync::{Arc, Mutex},
};
use wgpu::util::DeviceExt;

const CELL_BYTES: u64 = 32;
const PRESSURE_PASSES: usize = 64;
#[derive(Clone, Copy, Debug)]
#[repr(usize)]
enum Kernel {
    Splat,
    Buoyancy,
    Curl,
    Confinement,
    DiffuseVelocity,
    Divergence,
    Pressure,
    Gradient,
    AdvectVelocity,
    DiffuseDye,
    AdvectDye,
    Raster,
}
const KERNELS: [&str; 12] = [
    "splat",
    "buoyancy",
    "curl",
    "confinement",
    "diffuse_velocity",
    "divergence",
    "pressure",
    "gradient",
    "advect_velocity",
    "diffuse_dye",
    "advect_dye",
    "raster",
];
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Uniforms {
    size: [u32; 4],
    physics: [f32; 4],
    misc: [f32; 4],
    brush: [f32; 4],
    ink: [f32; 4],
    extra: [f32; 4],
}
#[derive(Debug)]
enum Op {
    Dispatch(Kernel, Uniforms),
    CopySource,
    ClearPressure,
}
type Completion = Arc<Mutex<Option<Result<(), String>>>>;
#[derive(Debug)]
struct Readback {
    buffer: wgpu::Buffer,
    done: Completion,
    generation: u64,
    width: u32,
    height: u32,
}
/// Top-to-bottom RGBA8 pixels, suitable for two pixels per terminal character.
#[derive(Debug)]
pub struct PixelFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<[u8; 4]>,
}
/// Cell buffers contain two vec4<f32>s per cell: velocity.xy (zw reserved),
/// followed by RGB dye (w reserved). A one-cell ghost border surrounds the grid.
#[derive(Debug)]
pub struct GpuFluid {
    pub width: usize,
    pub height: usize,
    pub adapter_name: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pipelines: Vec<wgpu::ComputePipeline>,
    cells: [wgpu::Buffer; 2],
    source: wgpu::Buffer,
    pressure: [wgpu::Buffer; 2],
    aux: wgpu::Buffer,
    pixels: wgpu::Buffer,
    pixel_size: (u32, u32),
    current: usize,
    pressure_current: usize,
    splats: Vec<Op>,
    pending: Option<Readback>,
    frame: Option<PixelFrame>,
    generation: u64,
}
impl GpuFluid {
    /// Requests only baseline WebGPU limits/features; failure is recoverable so
    /// the host can select the CPU solver. GPU initialization is asynchronous.
    pub async fn new(width: usize, height: usize) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("fluid"),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let entries: Vec<_> = (0..8)
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: if binding == 0 {
                        wgpu::BufferBindingType::Uniform
                    } else {
                        wgpu::BufferBindingType::Storage {
                            read_only: matches!(binding, 1 | 3 | 4),
                        }
                    },
                    has_dynamic_offset: binding == 0,
                    min_binding_size: if binding == 0 {
                        NonZeroU64::new(size_of::<Uniforms>() as u64)
                    } else {
                        None
                    },
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fluid"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fluid"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("fluid.wgsl"));
        let pipelines = KERNELS
            .iter()
            .map(|name| {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(name),
                    layout: Some(&pipeline_layout),
                    module: &shader,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    cache: None,
                })
            })
            .collect();
        if let Some(error) = validation.pop().await {
            return Err(error.to_string());
        }
        let width = width.clamp(8, 1024);
        let height = height.clamp(8, 768);
        let n = ((width + 2) * (height + 2)) as u64;
        let cells = std::array::from_fn(|_| buffer(&device, "cells", n * CELL_BYTES));
        let source = buffer(&device, "diffusion source", n * CELL_BYTES);
        let pressure = std::array::from_fn(|_| buffer(&device, "pressure", n * 4));
        let aux = buffer(&device, "divergence/curl", n * 8);
        let pixels = buffer(&device, "pixels", 4);
        Ok(Self {
            width,
            height,
            adapter_name,
            device,
            queue,
            layout,
            pipelines,
            cells,
            source,
            pressure,
            aux,
            pixels,
            pixel_size: (1, 1),
            current: 0,
            pressure_current: 0,
            splats: Vec::new(),
            pending: None,
            frame: None,
            generation: 0,
        })
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    /// The latest GPU state, for a browser render pipeline on the same device.
    /// Obtain this again after each step or resize because buffers alternate.
    pub fn state_buffer(&self) -> &wgpu::Buffer {
        &self.cells[self.current]
    }
    pub fn frame(&self) -> Option<&PixelFrame> {
        self.frame.as_ref()
    }
    fn uniforms(&self) -> Uniforms {
        Uniforms {
            size: [
                self.width as u32,
                self.height as u32,
                self.pixel_size.0,
                self.pixel_size.1,
            ],
            ..Zeroable::zeroed()
        }
    }
    /// Upload a CPU checkpoint once, rather than transferring fields per frame.
    pub fn upload(&mut self, fluid: &Fluid) {
        self.resize(fluid.width, fluid.height);
        self.splats.clear();
        let packed: Vec<[f32; 8]> = (0..fluid.u.len())
            .map(|i| {
                [
                    fluid.u[i],
                    fluid.v[i],
                    0.,
                    0.,
                    fluid.dye[0][i],
                    fluid.dye[1][i],
                    fluid.dye[2][i],
                    0.,
                ]
            })
            .collect();
        self.queue
            .write_buffer(self.state_buffer(), 0, bytemuck::cast_slice(&packed));
        self.invalidate_frame();
    }
    pub fn splat(
        &mut self,
        position: (f32, f32),
        velocity: (f32, f32),
        color: [f32; 3],
        amount: f32,
        radius: f32,
    ) {
        let mut u = self.uniforms();
        u.brush = [position.0, position.1, velocity.0, velocity.1];
        u.ink = [color[0], color[1], color[2], amount];
        u.extra[0] = radius.max(0.5);
        self.splats.push(Op::Dispatch(Kernel::Splat, u));
    }
    pub fn clear(&mut self) {
        self.splats.clear();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for b in &self.cells {
            encoder.clear_buffer(b, 0, None);
        }
        self.queue.submit([encoder.finish()]);
        self.invalidate_frame();
    }
    fn invalidate_frame(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.frame = None;
    }
    /// Preserves overlapping world cells using GPU-to-GPU copies, and leaves
    /// new cells empty. The following pass reconstructs the reflected boundary.
    pub fn resize(&mut self, width: usize, height: usize) -> bool {
        let (width, height) = (width.clamp(8, 1024), height.clamp(8, 768));
        if (width, height) == (self.width, self.height) {
            return false;
        }
        self.flush();
        let n = ((width + 2) * (height + 2)) as u64;
        let cells = std::array::from_fn(|_| buffer(&self.device, "cells", n * CELL_BYTES));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for y in 1..=height.min(self.height) {
            encoder.copy_buffer_to_buffer(
                self.state_buffer(),
                ((y * (self.width + 2) + 1) as u64) * CELL_BYTES,
                &cells[0],
                ((y * (width + 2) + 1) as u64) * CELL_BYTES,
                (width.min(self.width) as u64) * CELL_BYTES,
            );
        }
        self.queue.submit([encoder.finish()]);
        self.cells = cells;
        self.source = buffer(&self.device, "diffusion source", n * CELL_BYTES);
        self.pressure = std::array::from_fn(|_| buffer(&self.device, "pressure", n * 4));
        self.aux = buffer(&self.device, "divergence/curl", n * 8);
        self.width = width;
        self.height = height;
        self.current = 0;
        self.pressure_current = 0;
        // Zero-strength buoyancy copies the interior and refreshes ghost cells.
        self.execute(vec![Op::Dispatch(Kernel::Buoyancy, self.uniforms())]);
        self.invalidate_frame();
        true
    }
    pub fn step(&mut self, dt: f32, p: &Parameters) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        let mut u = self.uniforms();
        u.physics = [dt, p.viscosity, p.diffusion, p.vorticity];
        u.misc = [p.buoyancy, p.fade, 1., 0.];
        let mut ops = std::mem::take(&mut self.splats);
        ops.extend([
            Op::Dispatch(Kernel::Buoyancy, u),
            Op::Dispatch(Kernel::Curl, u),
            Op::Dispatch(Kernel::Confinement, u),
        ]);
        diffuse(
            &mut ops,
            u,
            dt * p.viscosity * 128. * 128.,
            Kernel::DiffuseVelocity,
        );
        project(&mut ops, u);
        ops.push(Op::Dispatch(Kernel::AdvectVelocity, u));
        project(&mut ops, u);
        diffuse(
            &mut ops,
            u,
            dt * p.diffusion * 128. * 128.,
            Kernel::DiffuseDye,
        );
        ops.push(Op::Dispatch(Kernel::AdvectDye, u));
        self.execute(ops);
    }
    /// Submit queued brush input, including while the clock is paused.
    pub fn flush(&mut self) {
        let ops = std::mem::take(&mut self.splats);
        if !ops.is_empty() {
            self.execute(ops);
        }
    }
    fn execute(&mut self, ops: Vec<Op>) {
        let stride = self.device.limits().min_uniform_buffer_offset_alignment as usize;
        let mut data = Vec::new();
        for op in &ops {
            if let Op::Dispatch(_, u) = op {
                let offset = data.len();
                data.resize(offset + stride, 0);
                data[offset..offset + size_of::<Uniforms>()].copy_from_slice(bytemuck::bytes_of(u));
            }
        }
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fluid step parameters"),
                contents: &data,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let groups: Vec<_> = (0..4)
            .map(|i| {
                let state = i / 2;
                let pressure = i % 2;
                let buffers = [
                    &self.cells[state],
                    &self.cells[1 - state],
                    &self.source,
                    &self.pressure[pressure],
                    &self.pressure[1 - pressure],
                    &self.aux,
                    &self.pixels,
                ];
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &uniform,
                        offset: 0,
                        size: NonZeroU64::new(size_of::<Uniforms>() as u64),
                    }),
                }];
                entries.extend(
                    buffers
                        .iter()
                        .enumerate()
                        .map(|(i, b)| wgpu::BindGroupEntry {
                            binding: i as u32 + 1,
                            resource: b.as_entire_binding(),
                        }),
                );
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("fluid step"),
                    layout: &self.layout,
                    entries: &entries,
                })
            })
            .collect();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut offset = 0;
        let mut iter = ops.iter().peekable();
        while let Some(op) = iter.peek() {
            match op {
                Op::CopySource => {
                    encoder.copy_buffer_to_buffer(
                        self.state_buffer(),
                        0,
                        &self.source,
                        0,
                        self.source.size(),
                    );
                    iter.next();
                }
                Op::ClearPressure => {
                    for b in &self.pressure {
                        encoder.clear_buffer(b, 0, None);
                    }
                    self.pressure_current = 0;
                    iter.next();
                }
                Op::Dispatch(..) => {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    while let Some(Op::Dispatch(kernel, u)) = iter.peek() {
                        pass.set_pipeline(&self.pipelines[*kernel as usize]);
                        pass.set_bind_group(
                            0,
                            &groups[self.current * 2 + self.pressure_current],
                            &[offset],
                        );
                        let (w, h) = if matches!(kernel, Kernel::Raster) {
                            (u.size[2], u.size[3])
                        } else {
                            (u.size[0] + 2, u.size[1] + 2)
                        };
                        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                        match kernel {
                            Kernel::Curl | Kernel::Divergence | Kernel::Raster => {}
                            Kernel::Pressure => self.pressure_current = 1 - self.pressure_current,
                            _ => self.current = 1 - self.current,
                        }
                        offset += stride as u32;
                        iter.next();
                    }
                }
            }
        }
        self.queue.submit([encoder.finish()]);
    }
    /// Returns promptly. At most one display readback is in flight; physics
    /// never waits for it. Browser hosts may render `state_buffer` directly.
    pub fn request_frame(&mut self, width: u32, height: u32, zoom: f32) -> Result<bool, String> {
        if width == 0 || height == 0 || !zoom.is_finite() || zoom <= 0. {
            return Err("invalid display dimensions or zoom".into());
        }
        let size = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|n| n.checked_mul(4))
            .ok_or("display size overflow")?;
        let max_groups = self.device.limits().max_compute_workgroups_per_dimension;
        if width.div_ceil(8) > max_groups || height.div_ceil(8) > max_groups {
            return Err("display exceeds GPU dispatch limits".into());
        }
        if size > self.device.limits().max_storage_buffer_binding_size {
            return Err("display exceeds GPU buffer limits".into());
        }
        if self.pending.is_some() {
            return Ok(false);
        }
        self.flush();
        if self.pixel_size != (width, height) {
            self.pixels = buffer(&self.device, "pixels", size);
            self.pixel_size = (width, height);
            self.invalidate_frame();
        }
        let mut u = self.uniforms();
        u.misc[2] = zoom;
        self.execute(vec![Op::Dispatch(Kernel::Raster, u)]);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("display readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.pixels, 0, &readback, 0, size);
        self.queue.submit([encoder.finish()]);
        let done: Completion = Arc::new(Mutex::new(None));
        let completion = done.clone();
        readback.map_async(wgpu::MapMode::Read, .., move |result| {
            *completion.lock().unwrap() = Some(result.map_err(|e| e.to_string()));
        });
        self.pending = Some(Readback {
            buffer: readback,
            done,
            generation: self.generation,
            width,
            height,
        });
        Ok(true)
    }
    /// Native hosts call this periodically without waiting. Browser callbacks
    /// are driven by the browser event loop (`Device::poll` is a no-op there).
    pub fn poll_frame(&mut self) -> Result<bool, String> {
        self.device
            .poll(wgpu::PollType::Poll)
            .map_err(|e| e.to_string())?;
        let result = self
            .pending
            .as_ref()
            .and_then(|p| p.done.lock().unwrap().take());
        let Some(result) = result else {
            return Ok(false);
        };
        let pending = self.pending.take().unwrap();
        result?;
        let fresh = pending.generation == self.generation;
        if fresh {
            let mapped = pending
                .buffer
                .get_mapped_range(..)
                .map_err(|e| e.to_string())?;
            let rgba = mapped
                .chunks_exact(4)
                .map(|v| [v[0], v[1], v[2], v[3]])
                .collect();
            self.frame = Some(PixelFrame {
                width: pending.width,
                height: pending.height,
                rgba,
            });
        }
        pending.buffer.unmap();
        Ok(fresh)
    }
}
fn buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
fn project(ops: &mut Vec<Op>, u: Uniforms) {
    ops.extend([Op::ClearPressure, Op::Dispatch(Kernel::Divergence, u)]);
    ops.extend((0..PRESSURE_PASSES).map(|_| Op::Dispatch(Kernel::Pressure, u)));
    ops.push(Op::Dispatch(Kernel::Gradient, u));
}
fn diffuse(ops: &mut Vec<Op>, mut u: Uniforms, a: f32, kernel: Kernel) {
    if a == 0. {
        return;
    }
    u.misc[3] = a;
    let q = 4. * a / (1. + 4. * a);
    let iterations = ((1e-6_f32.ln() / q.ln()).ceil() as usize).clamp(2, 20);
    ops.push(Op::CopySource);
    ops.extend((0..iterations).map(|_| Op::Dispatch(kernel, u)));
}

#[cfg(all(test, feature = "terminal", not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::{action::Action, reducer::reducer, state::AppState};
    use std::time::Duration;

    fn wait(gpu: &GpuFluid) {
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
    }
    fn download(gpu: &mut GpuFluid) -> Fluid {
        gpu.flush();
        let size = gpu.state_buffer().size();
        let target = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test checkpoint"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(gpu.state_buffer(), 0, &target, 0, size);
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        target.map_async(wgpu::MapMode::Read, .., move |r| tx.send(r).unwrap());
        wait(gpu);
        rx.recv().unwrap().unwrap();
        let data = target.get_mapped_range(..).unwrap();
        let mut fluid = Fluid::new(gpu.width, gpu.height);
        for (i, bytes) in data.chunks_exact(32).enumerate() {
            let cell: [f32; 8] = bytemuck::pod_read_unaligned(bytes);
            fluid.u[i] = cell[0];
            fluid.v[i] = cell[1];
            for c in 0..3 {
                fluid.dye[c][i] = cell[4 + c];
            }
        }
        drop(data);
        target.unmap();
        fluid
    }
    fn divergence(f: &Fluid) -> f32 {
        let stride = f.width + 2;
        (2..f.height)
            .flat_map(|y| {
                (2..f.width).map(move |x| {
                    let i = f.index(x, y);
                    (f.u[i + 1] - f.u[i - 1] + f.v[i + stride] - f.v[i - stride]).powi(2)
                })
            })
            .sum::<f32>()
            .sqrt()
    }
    fn quiet() -> Parameters {
        Parameters {
            viscosity: 0.,
            diffusion: 0.,
            vorticity: 0.,
            buoyancy: 0.,
            fade: 0.,
            ..Parameters::default()
        }
    }

    // Ordinary cargo test remains usable on CI without graphics hardware.
    // Run explicitly with: cargo test gpu::tests -- --ignored --nocapture
    #[test]
    #[ignore = "requires a real WebGPU-compatible GPU"]
    fn numerical_solver_and_display_lifecycle() {
        let mut gpu =
            pollster::block_on(GpuFluid::new(32, 24)).expect("GPU required for this test");
        println!("GPU: {}", gpu.adapter_name);
        gpu.step(1. / 60., &quiet());
        let rest = download(&mut gpu);
        assert!(rest
            .u
            .iter()
            .chain(&rest.v)
            .chain(rest.dye.iter().flatten())
            .all(|v| *v == 0.));

        // The two diffusion algorithms must agree within a small numerical
        // tolerance when there is no advection, vorticity, or buoyancy.
        let mut cpu = Fluid::new(32, 24);
        cpu.splat((16., 12.), (0., 0.), [0.3, 0.8, 1.], 4., 3.);
        gpu.upload(&cpu);
        let p = Parameters {
            diffusion: 0.0001,
            fade: 0.2,
            ..quiet()
        };
        cpu.step(1. / 60., &p);
        gpu.step(1. / 60., &p);
        let actual = download(&mut gpu);
        let error = cpu
            .dye
            .iter()
            .flatten()
            .zip(actual.dye.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f32::max);
        assert!(error < 0.001, "diffusion/fade error: {error}");
        gpu.request_frame(32, 24, 1.).unwrap();
        wait(&gpu);
        assert!(gpu.poll_frame().unwrap());
        let frame = gpu.frame().unwrap();
        assert!(frame.rgba.iter().any(|c| c[1] > 24));
        assert!(frame.rgba.iter().all(|c| c[3] == 255));
        let mapped = &frame.rgba[11 * 32 + 15]; // x=16,y=12 at unit zoom
        let i = actual.index(16, 12);
        let expected = (24. + 231. * (1. - (-actual.dye[1][i] * 0.8).exp())).round() as u8;
        assert!((i16::from(mapped[1]) - i16::from(expected)).abs() <= 1);

        cpu.clear();
        cpu.splat((16., 12.), (30., -20.), [1.; 3], 4., 3.);
        let before = divergence(&cpu);
        gpu.upload(&cpu);
        gpu.step(1. / 60., &quiet());
        let projected = download(&mut gpu);
        assert!(divergence(&projected) < before * 0.8);
        for y in 1..=gpu.height {
            assert_eq!(
                projected.u[projected.index(0, y)],
                -projected.u[projected.index(1, y)]
            );
        }

        // Clipping and world-coordinate resize work without CPU round trips.
        let i = projected.index(16, 12);
        let value = projected.dye[0][i];
        gpu.resize(48, 40);
        let expanded = download(&mut gpu);
        assert_eq!(expanded.dye[0][expanded.index(16, 12)], value);
        assert_eq!(expanded.dye[0][expanded.index(40, 35)], 0.);
        gpu.resize(20, 16);
        let cropped = download(&mut gpu);
        assert_eq!(cropped.dye[0][cropped.index(16, 12)], value);

        // A completed pre-clear readback must never restore stale ink.
        gpu.request_frame(20, 16, 1.).unwrap();
        gpu.clear();
        wait(&gpu);
        assert!(!gpu.poll_frame().unwrap());
        assert!(gpu.frame().is_none());
        gpu.request_frame(20, 16, 1.).unwrap();
        wait(&gpu);
        assert!(gpu.poll_frame().unwrap());
        assert!(gpu
            .frame()
            .unwrap()
            .rgba
            .iter()
            .all(|p| *p == [23, 24, 31, 255]));

        // Input while paused still reaches the GPU and triggers a fresh frame.
        let mut state = AppState {
            fluid: Fluid::new(20, 16),
            gpu: Some(gpu),
            paused: true,
            cursor: (10., 8.),
            ..AppState::default()
        };
        reducer(&mut state, Action::Inject);
        assert!(!state.simulate(1. / 60.));
        state.update_gpu_display(20, 8).unwrap();
        wait(state.gpu.as_ref().unwrap());
        assert!(state.update_gpu_display(20, 8).unwrap());
        assert!(state
            .gpu
            .as_ref()
            .unwrap()
            .frame()
            .unwrap()
            .rgba
            .iter()
            .any(|p| p[1] > 24));
        reducer(&mut state, Action::Clear);
        reducer(&mut state, Action::Step);
        assert_eq!(state.steps, 1);
        let empty = download(state.gpu.as_mut().unwrap());
        assert!(empty.dye.iter().flatten().all(|v| *v == 0.));

        // Maximum settings should stay finite and keep dye in its physical range.
        let gpu = state.gpu.as_mut().unwrap();
        gpu.splat((10., 8.), (200., -200.), [1.; 3], 12., 12.);
        let extreme = Parameters {
            viscosity: 0.01,
            diffusion: 0.01,
            vorticity: 40.,
            buoyancy: -3.,
            fade: 0.,
            ..quiet()
        };
        for _ in 0..60 {
            gpu.step(1. / 30., &extreme);
        }
        let fluid = download(gpu);
        assert!(fluid.u.iter().chain(&fluid.v).all(|v| v.is_finite()));
        assert!(fluid
            .dye
            .iter()
            .flatten()
            .all(|v| v.is_finite() && (0. ..=24.).contains(v)));
    }
}
