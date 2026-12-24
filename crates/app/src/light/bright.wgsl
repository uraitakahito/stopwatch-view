// 明るい所の段: 形まで描いた絵から、明るさが 0.85〜1.35 を越える所だけを取り出す（半分の大きさに）。

@group(1) @binding(0) var image: texture_2d<f32>;

// にじみの強さ。
const BLOOM = 0.45;

@fragment
fn fs_bright(i: Full) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(image, smooth_sampler, i.uv, 0.0).rgb;
    let peak = max(c.r, max(c.g, c.b));
    return vec4<f32>(c * smoothstep(0.85, 1.35, peak) * BLOOM, 1.0);
}
