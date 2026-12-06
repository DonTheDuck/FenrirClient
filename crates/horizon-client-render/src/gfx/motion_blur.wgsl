// Fenrir's motion blur (`motion_blur.rs`): the frame and the last frames' blend mix into a new
// blend, kept in half float; then the blend is the frame. Light above 1 stays (docs/hdr-passes.md).
struct Blur {
    // How much of the last frames stays, 0..0.97.
    keep: f32,
    // The sharp centre's radius, in screen heights (0: none).
    centre: f32,
    // Width over height.
    aspect: f32,
    _pad: f32,
};

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var history: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;
@group(0) @binding(3) var<uniform> blur: Blur;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn clean(c: vec4<f32>) -> vec4<f32> {
    // No NaN, infinity or negative value goes into the history.
    let ok = (c == c) & (abs(c) < vec4<f32>(65000.0));
    return max(select(vec4<f32>(0.0), c, ok), vec4<f32>(0.0));
}

@fragment
fn fs_blend(in: Out) -> @location(0) vec4<f32> {
    let now = clean(textureSampleLevel(frame, smp, in.uv, 0.0));
    let before = clean(textureSampleLevel(history, smp, in.uv, 0.0));
    var keep = blur.keep;
    if blur.centre > 0.0 {
        let d = length((in.uv - vec2<f32>(0.5)) * vec2<f32>(blur.aspect, 1.0));
        keep = keep * smoothstep(blur.centre * 0.5, blur.centre * 0.5 + 0.12, d);
    }
    return vec4<f32>(mix(now.rgb, before.rgb, keep), now.a);
}

@fragment
fn fs_show(in: Out) -> @location(0) vec4<f32> {
    return textureSampleLevel(history, smp, in.uv, 0.0);
}
