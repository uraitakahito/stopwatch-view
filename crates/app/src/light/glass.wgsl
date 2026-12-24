// 板の段（ガラスと光）: 地を描き、板の内は、ぼかした地を透かして少し明るくし、上の縁を光らせる。板の外には柔らかい影。

@group(1) @binding(0) var blurred: texture_2d<f32>;

@fragment
fn fs_glass(i: Full) -> @location(0) vec4<f32> {
    let k = dot_px();
    let p = i.pos.xy;
    var c = backdrop(i.uv) + dither(p);
    let behind = textureSampleLevel(blurred, smooth_sampler, i.uv, 0.0).rgb;
    for (var j = 0; j < i32(view.size.w); j++) {
        let b = panel_rect(j);
        let d = box(p - (b.xy + b.zw * 0.5), b.zw * 0.5, panel_round(j));
        c *= 1.0 - 0.35 * exp(-max(d, 0.0) / (18.0 * k)) * step(0.0, d);
        let m = 1.0 - smoothstep(-1.0, 1.0, d);
        if (m <= 0.0) {
            continue;
        }
        // 板の上の端からの割合（上が 1）。
        let top = 1.0 - clamp((p.y - b.y) / b.w, 0.0, 1.0);
        var inside = behind * 1.02 + vec3<f32>(0.018, 0.026, 0.045) + vec3<f32>(0.03, 0.045, 0.07) * pow(top, 8.0);
        let rim = exp(-abs(d + k) / (1.2 * k));
        inside += vec3<f32>(0.30, 0.48, 0.72) * rim * (0.18 + 0.45 * pow(top, 4.0));
        c = mix(c, inside, m);
    }
    return put(c, 1.0);
}
