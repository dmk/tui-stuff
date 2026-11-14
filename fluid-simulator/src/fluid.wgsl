// Baseline WebGPU only: f32 storage buffers and 8x8 compute workgroups.
// Every state-producing pass also computes reflected ghost cells. Reads always
// come from a different buffer, including the boundary's interior neighbors.
struct Cell { flow: vec4<f32>, dye: vec4<f32> }
struct Params {
    size: vec4<u32>, // interior width/height, output pixel width/height
    physics: vec4<f32>, // dt, viscosity, diffusion, vorticity
    misc: vec4<f32>, // buoyancy, fade, display zoom, diffusion coefficient
    brush: vec4<f32>, // position.xy, velocity.xy
    ink: vec4<f32>, // color.rgb, amount
    extra: vec4<f32>, // brush radius
}
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> src: array<Cell>;
@group(0) @binding(2) var<storage, read_write> dst: array<Cell>;
@group(0) @binding(3) var<storage, read> original: array<Cell>;
@group(0) @binding(4) var<storage, read> pressure_in: array<f32>;
@group(0) @binding(5) var<storage, read_write> pressure_out: array<f32>;
@group(0) @binding(6) var<storage, read_write> aux: array<vec2<f32>>; // divergence, curl
@group(0) @binding(7) var<storage, read_write> pixels: array<u32>;
fn index(q: vec2<u32>) -> u32 { return q.y * (p.size.x + 2u) + q.x; }
fn interior(q: vec2<u32>) -> vec2<u32> { return clamp(q, vec2(1u), p.size.xy); }
fn outside(q: vec2<u32>) -> bool { return any(q >= p.size.xy + vec2(2u)); }
fn store(q: vec2<u32>, value: Cell) {
    var c = value;
    // Corners average the two adjoining reflected edges in the CPU solver.
    let wall = q != interior(q);
    c.flow.x *= select(1., -1., wall.x);
    c.flow.y *= select(1., -1., wall.y);
    if all(wall) { c.flow = vec4(0.); }
    dst[index(q)] = c;
}
fn sample_cell(pos: vec2<f32>) -> Cell {
    let xy = clamp(pos, vec2(0.5), vec2<f32>(p.size.xy) + vec2(0.5));
    let lo = vec2<u32>(xy);
    let t = fract(xy);
    let i = index(lo);
    let s = p.size.x + 2u;
    let a = src[i]; let b = src[i + 1u];
    let c = src[i + s]; let d = src[i + s + 1u];
    return Cell(mix(mix(a.flow, b.flow, t.x), mix(c.flow, d.flow, t.x), t.y),
                mix(mix(a.dye, b.dye, t.x), mix(c.dye, d.dye, t.x), t.y));
}
@compute @workgroup_size(8, 8)
fn splat(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let xy = interior(q);
    var c = src[index(xy)];
    let delta = vec2<f32>(xy) - p.brush.xy;
    let d = dot(delta, delta) / (p.extra.x * p.extra.x);
    if d <= 4. {
        let weight = exp(-d * 2.);
        c.flow = vec4(clamp(c.flow.xy + p.brush.zw * weight, vec2(-200.), vec2(200.)), 0., 0.);
        c.dye = min(c.dye + vec4(p.ink.xyz * p.ink.w * weight, 0.), vec4(24.));
    }
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn buoyancy(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    var c = src[index(interior(q))];
    c.flow.y -= p.misc.x * (c.dye.x + c.dye.y + c.dye.z) / 3. * p.physics.x * 12.;
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn curl(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u;
    aux[index(q)] = vec2(0., 0.5 * (src[i+1u].flow.y - src[i-1u].flow.y - src[i+s].flow.x + src[i-s].flow.x));
}
@compute @workgroup_size(8, 8)
fn confinement(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let xy = interior(q); let i = index(xy); let s = p.size.x + 2u;
    var c = src[i];
    if all(xy > vec2(1u)) && all(xy < p.size.xy) {
        let g = 0.5 * vec2(abs(aux[i+1u].y) - abs(aux[i-1u].y), abs(aux[i+s].y) - abs(aux[i-s].y));
        let force = p.physics.w * 0.15 * aux[i].y * p.physics.x;
        c.flow = vec4(clamp(c.flow.xy + vec2(g.y, -g.x) / (length(g) + 1e-5) * force, vec2(-200.), vec2(200.)), 0., 0.);
    }
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn diffuse_velocity(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u; let a = p.misc.w;
    var c = src[i];
    c.flow = (original[i].flow + a * (src[i-1u].flow + src[i+1u].flow + src[i-s].flow + src[i+s].flow)) / (1. + 4.*a);
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn divergence(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u;
    aux[index(q)] = vec2(-0.5 * (src[i+1u].flow.x - src[i-1u].flow.x + src[i+s].flow.y - src[i-s].flow.y), 0.);
}
@compute @workgroup_size(8, 8)
fn pressure(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u;
    pressure_out[index(q)] = 0.25 * (aux[i].x + pressure_in[i-1u] + pressure_in[i+1u] + pressure_in[i-s] + pressure_in[i+s]);
}
@compute @workgroup_size(8, 8)
fn gradient(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u;
    var c = src[i];
    c.flow = vec4(c.flow.xy - 0.5 * vec2(pressure_in[i+1u] - pressure_in[i-1u], pressure_in[i+s] - pressure_in[i-s]), 0., 0.);
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn advect_velocity(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let xy = interior(q); var c = src[index(xy)];
    let value = sample_cell(vec2<f32>(xy) - p.physics.x * c.flow.xy);
    c.flow = clamp(value.flow, vec4(-200.), vec4(200.));
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn diffuse_dye(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let i = index(interior(q)); let s = p.size.x + 2u; let a = p.misc.w;
    var c = src[i];
    c.dye = (original[i].dye + a * (src[i-1u].dye + src[i+1u].dye + src[i-s].dye + src[i+s].dye)) / (1. + 4.*a);
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn advect_dye(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if outside(q) { return; }
    let xy = interior(q); var c = src[index(xy)];
    c.dye = clamp(sample_cell(vec2<f32>(xy) - p.physics.x * c.flow.xy).dye * exp(-p.misc.y * p.physics.x), vec4(0.), vec4(24.));
    store(q, c);
}
@compute @workgroup_size(8, 8)
fn raster(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = id.xy; if any(q >= p.size.zw) { return; }
    let pos = clamp(vec2(1.) + vec2<f32>(q) / p.misc.z, vec2(1.), vec2<f32>(p.size.xy));
    let dye = clamp(sample_cell(pos).dye.xyz, vec3(0.), vec3(24.));
    let base = vec3(23., 24., 31.);
    let color = vec3<u32>(round(base + (vec3(255.) - base) * (vec3(1.) - exp(-dye * 0.8))));
    pixels[q.y * p.size.z + q.x] = color.x | (color.y << 8u) | (color.z << 16u) | (255u << 24u);
}
