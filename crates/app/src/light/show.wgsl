// 合わせの段: 形まで描いた絵に、2 つの広さのにじみを足し、1 を越えた分を柔らかく抑えて、egui の枠に描く。

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var near: texture_2d<f32>;
@group(1) @binding(2) var far: texture_2d<f32>;

@fragment
fn fs_show(i: Full) -> @location(0) vec4<f32> {
    let tap = textureSampleLevel(scene, smooth_sampler, i.uv, 0.0).rgb;
    let glow = textureSampleLevel(near, smooth_sampler, i.uv, 0.0).rgb * 0.9
        + textureSampleLevel(far, smooth_sampler, i.uv, 0.0).rgb * 1.1;
    let c = tap + glow;
    return put(c / (1.0 + max(c - 1.0, vec3<f32>(0.0)) * 0.5), 1.0);
}
