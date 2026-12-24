// ぼかしの段: 横か縦の 9 か所を、gauss の重みで混ぜる。1 か所の間は `SPREAD` 点（light.rs が前に足す）。
// 読む絵と書く絵の大きさが違ってもよい（間は、描く枠の点で決まる）。

@group(1) @binding(0) var image: texture_2d<f32>;

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(image, smooth_sampler, uv, 0.0).rgb;
}

fn blurred(uv: vec2<f32>, along: vec2<f32>) -> vec4<f32> {
    let d = along * SPREAD * dot_px() / view.size.xy;
    var c = tap(uv) * 0.227;
    c += (tap(uv + d) + tap(uv - d)) * 0.194;
    c += (tap(uv + d * 2.0) + tap(uv - d * 2.0)) * 0.121;
    c += (tap(uv + d * 3.0) + tap(uv - d * 3.0)) * 0.054;
    c += (tap(uv + d * 4.0) + tap(uv - d * 4.0)) * 0.016;
    return vec4<f32>(c, 1.0);
}

@fragment
fn fs_across(i: Full) -> @location(0) vec4<f32> {
    return blurred(i.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn fs_down(i: Full) -> @location(0) vec4<f32> {
    return blurred(i.uv, vec2<f32>(0.0, 1.0));
}
