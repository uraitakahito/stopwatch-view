// 地の段: 地の色を描く（ガラスと光では、半分の大きさに描いて、後の段がぼかす）。

@fragment
fn fs_back(i: Full) -> @location(0) vec4<f32> {
    return put(backdrop(i.uv) + dither(i.pos.xy), 1.0);
}
