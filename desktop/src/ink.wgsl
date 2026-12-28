// The surface of the page: the same drawing as in apple/Notation/Canvas/Renderer.swift.

struct Uniforms {
    transform: vec4f,   // xy: scale and rotation (scale * cos, scale * sin), zw: offset
    viewport: vec2f,    // pixels
    unused: vec2f,
}

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var paper: texture_2d<f32>;
@group(1) @binding(1) var paper_sampler: sampler;

struct VertexIn {
    @location(0) position: vec2f,
    @location(1) depth: f32,
    @location(2) color: vec4f,
    @location(3) material: u32,
    @location(4) edge: f32,
    @location(5) texture_scale: f32,
}

struct VertexOut {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) page: vec2f,           // in page points, for paper-fixed textures
    @location(2) edge: f32,             // 0 centre line, +-1 stroke edges
    @location(3) @interpolate(flat) texture_scale: f32,
    @location(4) @interpolate(flat) material: u32,
}

@vertex
fn mesh_vertex(in: VertexIn) -> VertexOut {
    let t = u.transform;
    let p = in.position;
    let px = vec2f(p.x * t.x - p.y * t.y, p.x * t.y + p.y * t.x) + t.zw;
    var o: VertexOut;
    o.position = vec4f(px.x / u.viewport.x * 2.0 - 1.0, 1.0 - px.y / u.viewport.y * 2.0, in.depth, 1.0);
    o.color = in.color;
    o.page = p;
    o.edge = in.edge;
    o.texture_scale = in.texture_scale;
    o.material = in.material;
    return o;
}

// Page points covered by one tile of the paper texture.
const PAPER_TILE = 192.0;

@fragment
fn mesh_fragment(in: VertexOut) -> @location(0) vec4f {
    let c = in.color;
    // Graphite on paper. `paper` is the height of the paper's tooth with a uniform
    // distribution; the lead only touches the tooth above 1 - coverage, so light
    // pressure catches the peaks and firm pressure fills the valleys. Under the grain
    // lies an even film, that keeps the centre legible; both fade out at the edges.
    let uv = in.page / (PAPER_TILE * in.texture_scale);
    let h = textureSampleLevel(paper, paper_sampler, uv, 0.0).r;
    let tooth = fwidth(h);
    let texels = length(fwidth(uv)) * f32(textureDimensions(paper).x);
    if (in.material != 1u) {
        return c;
    }
    let fade = 1.0 - smoothstep(0.0, 1.0, abs(in.edge));
    let coverage = c.a * mix(0.5, 1.0, fade);
    let threshold = 1.0 - coverage;
    // Soft: the tooth shades the line, it does not break it into dots.
    let w = max(tooth * 0.75, 0.24);
    // Zoomed out the tooth is smaller than a pixel: show its average instead.
    let grain = mix(smoothstep(threshold - w, threshold + w, h), coverage, saturate((texels - 1.6) / 2.0));
    return vec4f(c.rgb, mix(grain, c.a, 0.35) * fade * 0.95);
}

// Pictures of imported pages: the texture coordinates come in `edge` and
// `texture_scale`.
struct ImageOut {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn image_vertex(in: VertexIn) -> ImageOut {
    let t = u.transform;
    let p = in.position;
    let px = vec2f(p.x * t.x - p.y * t.y, p.x * t.y + p.y * t.x) + t.zw;
    var o: ImageOut;
    o.position = vec4f(px.x / u.viewport.x * 2.0 - 1.0, 1.0 - px.y / u.viewport.y * 2.0, 0.5, 1.0);
    o.uv = vec2f(in.edge, in.texture_scale);
    return o;
}

@fragment
fn image_fragment(in: ImageOut) -> @location(0) vec4f {
    return textureSample(paper, paper_sampler, in.uv);
}
