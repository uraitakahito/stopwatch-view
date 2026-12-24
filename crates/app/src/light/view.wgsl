// どの段も使う物: 毎枚送る値と、位置・色・地の計算。
//
// 位置は、枠の左上からの画素（egui の点に、画面の 1 点の画素の数を掛けた物）。色は gamma の値で計算する（下書きの WebGL2 と
// 同じ）。egui の枠が sRGB の形なら、枠に描く段だけが、出す時に linear に直す（`LINEAR_OUT`。light.rs の `code` が足す）。

// 並びは light.rs の View と同じ。
struct View {
    // 描く枠の幅と高さ（画素）・画面の 1 点の画素の数・板の数。
    size: vec4<f32>,
    // 板の左上の x・y と、幅・高さ（点）。
    panels: array<vec4<f32>, 24>,
    // 板の角の丸みの半径（点。4 枚ずつ）。
    rounds: array<vec4<f32>, 6>,
};
@group(0) @binding(0) var<uniform> view: View;
// 絵を、画素の間も混ぜて読む（端の外は端の色）。
@group(0) @binding(1) var smooth_sampler: sampler;

// 四角の角 `v`（0〜3）の、真ん中からの位置（-1〜1）。
fn corner(v: u32) -> vec2<f32> {
    return vec2<f32>(f32(v & 1u) * 2.0 - 1.0, f32(v >> 1u) * 2.0 - 1.0);
}

// 枠の全面を 1 枚で覆う四角。`uv` は、左上が 0・右下が 1。
struct Full {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) v: u32) -> Full {
    let c = corner(v);
    return Full(vec4<f32>(c, 0.0, 1.0), vec2<f32>(0.5 + 0.5 * c.x, 0.5 - 0.5 * c.y));
}

// 画素の位置を、描く位置にする。
fn clip(px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(px.x / view.size.x * 2.0 - 1.0, 1.0 - px.y / view.size.y * 2.0, 0.0, 1.0);
}

// 画面の 1 点の画素の数（点で決めた長さを、画素にする）。
fn dot_px() -> f32 {
    return view.size.z;
}

// 真ん中が原点の、半分の幅 `half_size`・角の丸み `r` の角丸の四角までの距離（内は負）。
fn box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// 板 `k` の左上と幅・高さ、角の丸み（どちらも画素）。
fn panel_rect(k: i32) -> vec4<f32> {
    return view.panels[k] * dot_px();
}
fn panel_round(k: i32) -> f32 {
    return view.rounds[k / 4][k % 4] * dot_px();
}

// 地の色: 左上が明るい紺から暗い紺へ、右上に淡い光。
fn backdrop(uv: vec2<f32>) -> vec3<f32> {
    let g = vec2<f32>(uv.x, 1.0 - uv.y);
    let q = g - vec2<f32>(0.25, 1.05);
    let far = smoothstep(0.0, 1.25, length(q * vec2<f32>(1.0, view.size.y / view.size.x * 1.6)));
    var c = mix(vec3<f32>(0.07, 0.11, 0.22), vec3<f32>(0.02, 0.035, 0.08), far);
    let lamp = length((g - vec2<f32>(0.82, 0.95)) * vec2<f32>(1.0, 0.6)) * 3.0;
    return c + vec3<f32>(0.05, 0.12, 0.22) * exp(-lamp * lamp);
}

// 暗い地の坂に段が見えないように、1 段に満たない幅で散らす値（画素ごと）。
fn dither(px: vec2<f32>) -> vec3<f32> {
    let n = fract(52.9829189 * fract(dot(floor(px), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return vec3<f32>(n / 255.0);
}

// gamma の値を、linear にする。
fn linear(c: vec3<f32>) -> vec3<f32> {
    let k = max(c, vec3<f32>(0.0));
    return select(pow((k + 0.055) / 1.055, vec3<f32>(2.4)), k / 12.92, k < vec3<f32>(0.04045));
}

// 色 `c`（gamma の値）と濃さ `a` を、出す値（濃さを掛けた色）にする。
fn put(c: vec3<f32>, a: f32) -> vec4<f32> {
    var k = c;
    if (LINEAR_OUT) {
        k = linear(c);
    }
    return vec4<f32>(k * a, a);
}
