// 形の段: 形 1 つ（scene.rs の Instance）を四角 1 枚で描き、画素ごとに形までの距離（SDF）から塗る。
// 帯・落ち・点は、真ん中が明るい管にし、光の強さを掛ける（1 を越えた所を、後の段がにじませる）。

// 種類（scene.rs の Kind と同じ番号）。
const KIND_BAR = 0;
const KIND_WAIT = 1;
const KIND_FAIL = 2;
const KIND_DOT = 3;
const KIND_LINE = 4;
const KIND_RING = 5;
const KIND_SHADOW = 6;

struct Shaped {
    @builtin(position) pos: vec4<f32>,
    // 形の真ん中からの位置（線分では、枠の左上からの位置。画素）。
    @location(0) local: vec2<f32>,
    // 半分の幅と高さ（画素。線分では 0）。
    @location(1) @interpolate(flat) half_size: vec2<f32>,
    // 丸みの半径（画素）・種類・色の r と g。
    @location(2) @interpolate(flat) a: vec4<f32>,
    // 色の b・濃さ・光の強さ。
    @location(3) @interpolate(flat) b: vec3<f32>,
    // 線分の始めと終わり（画素）。
    @location(4) @interpolate(flat) segment: vec4<f32>,
};

@vertex
fn vs_shape(
    @builtin(vertex_index) v: u32,
    @location(0) rect: vec4<f32>,
    @location(1) a: vec4<f32>,
    @location(2) b: vec3<f32>,
) -> Shaped {
    let k = dot_px();
    let kind = i32(a.y + 0.5);
    let at = corner(v) * 0.5 + 0.5;
    // 縁をなめらかにする分と、影の広がる分だけ、四角を広げる。
    let pad = (3.0 + select(0.0, 8.0, kind == KIND_SHADOW)) * k;
    let r = a.x * k;
    var o: Shaped;
    if (kind == KIND_LINE) {
        let start = rect.xy * k;
        let end = rect.zw * k;
        let px = mix(min(start, end) - r - pad, max(start, end) + r + pad, at);
        o.pos = clip(px);
        o.local = px;
        o.half_size = vec2<f32>(0.0);
        o.segment = vec4<f32>(start, end);
    } else {
        let lo = rect.xy * k;
        let size = rect.zw * k;
        let px = mix(lo - pad, lo + size + pad, at);
        o.pos = clip(px);
        o.local = px - (lo + size * 0.5);
        o.half_size = size * 0.5;
        o.segment = vec4<f32>(0.0);
    }
    o.a = vec4<f32>(r, a.yzw);
    o.b = b;
    return o;
}

@fragment
fn fs_shape(i: Shaped) -> @location(0) vec4<f32> {
    let k = dot_px();
    let r = i.a.x;
    let kind = i32(i.a.y + 0.5);
    let alpha = i.b.y;
    let emit = i.b.z;
    var d: f32;
    if (kind == KIND_LINE) {
        let pa = i.local - i.segment.xy;
        let ba = i.segment.zw - i.segment.xy;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 0.0001), 0.0, 1.0);
        d = length(pa - ba * h) - r;
    } else {
        d = box(i.local, i.half_size, r);
    }
    if (kind == KIND_SHADOW) {
        let s = exp(-max(d, 0.0) / (4.0 * k)) * alpha * select(0.0, 1.0, d < 6.0 * k);
        return put(vec3<f32>(0.0), s);
    }
    if (kind == KIND_RING) {
        let w = max(1.2 * k, r * 0.32);
        d = abs(d + w) - w;
    }
    let m = 1.0 - smoothstep(-0.6, 0.6, d);
    if (m <= 0.0) {
        discard;
    }
    var c = vec3<f32>(i.a.zw, i.b.x);
    if (kind == KIND_WAIT) {
        // 斜めの縞（色だけで分けない）。
        let s = step(0.5, fract((i.local.x + i.local.y) / (5.0 * k)));
        c *= mix(0.45, 1.0, s);
    }
    if (kind == KIND_BAR || kind == KIND_FAIL || kind == KIND_DOT) {
        // 上が -1・下が 1。真ん中ほど白く明るい。
        let y = select(0.0, i.local.y / i.half_size.y, i.half_size.y > 0.0);
        let core = exp(-y * y * 4.0);
        c = mix(c * 0.75, mix(c, vec3<f32>(1.0), 0.55), core) * emit;
    }
    return put(c, alpha * m);
}
