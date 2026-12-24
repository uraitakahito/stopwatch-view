// 面の段: 三角を、角ごとの色と濃さで塗る。

struct Filled {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_area(@location(0) at: vec2<f32>, @location(1) color: vec4<f32>) -> Filled {
    return Filled(clip(at * dot_px()), color);
}

@fragment
fn fs_area(i: Filled) -> @location(0) vec4<f32> {
    return put(i.color.rgb, i.color.a);
}
