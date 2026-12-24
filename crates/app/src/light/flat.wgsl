// 板の段（光なし）: 地の上に、平らな半透明の板と、縁の細い光と、外の柔らかい影を重ねる。

@fragment
fn fs_flat(i: Full) -> @location(0) vec4<f32> {
    let k = dot_px();
    let p = i.pos.xy;
    // 重ねた色（濃さを掛けた値）と濃さ。
    var sum = vec4<f32>(0.0);
    for (var j = 0; j < i32(view.size.w); j++) {
        let b = panel_rect(j);
        let d = box(p - (b.xy + b.zw * 0.5), b.zw * 0.5, panel_round(j));
        let shade = 0.35 * exp(-max(d, 0.0) / (18.0 * k)) * step(0.0, d);
        sum = vec4<f32>(0.0, 0.0, 0.0, shade) + sum * (1.0 - shade);
        let a = 0.6 * (1.0 - smoothstep(-1.0, 1.0, d));
        let rim = exp(-abs(d + k) / (1.2 * k));
        let fill = vec3<f32>(0.10, 0.15, 0.26) + vec3<f32>(0.30, 0.48, 0.72) * rim * 0.4;
        sum = vec4<f32>(fill * a, a) + sum * (1.0 - a);
    }
    return put(sum.rgb / max(sum.a, 0.0001), sum.a);
}
