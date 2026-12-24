//! 光の段（[`crate::light`]）が描く物の、ただの値。画面が埋め、描き手が GPU に送る。
//!
//! 位置と長さは、みな egui の点（画面の 1 点。画素の数は `pixels_per_point` を掛けた物）。字は入らない（egui が上に描く）。
use egui::{Pos2, Rect};

/// 形の種類（[`Instance::kind`] の値。`light/shape.wgsl` の `KIND_…` と同じ番号）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 動いた帯（真ん中が明るい管）。
    Bar = 0,
    /// 待った帯（斜めの縞。色だけで分けない）。
    Wait = 1,
    /// 落ちた帯（管）。
    Fail = 2,
    /// 点（管と同じ光り方）。
    Dot = 3,
    /// 線分（[`Instance::segment`]）。
    Line = 4,
    /// 輪（中が抜けた角丸の四角）。
    Ring = 5,
    /// 影（外へ柔らかく消える黒）。同じ枚の、ほかの形より先に描く。
    Shadow = 6,
}

/// 形 1 つ（GPU に送る形。f32 が 11 個で 44 byte。`light/shape.wgsl` の `vs_shape` の 3 つの入力と同じ並び）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Instance {
    /// 左上の x・y と、幅・高さ。線分では、始めの x・y と終わりの x・y。
    pub rect: [f32; 4],
    /// 角の丸みの半径（線分では、太さの半分）。
    pub round: f32,
    /// 種類（[`Kind`] の番号）。
    pub kind: f32,
    /// 色（gamma の値。0〜1）。
    pub color: [f32; 3],
    /// 濃さ（0〜1）。
    pub alpha: f32,
    /// 光の強さ（色に掛ける。1 を越えた所は、光の段がにじませる）。
    pub emit: f32,
}

impl Instance {
    /// 角丸の四角の形。
    pub fn shape(
        kind: Kind,
        rect: Rect,
        round: f32,
        color: [f32; 3],
        alpha: f32,
        emit: f32,
    ) -> Self {
        Self {
            rect: [rect.min.x, rect.min.y, rect.width(), rect.height()],
            round,
            kind: kind as u8 as f32,
            color,
            alpha,
            emit,
        }
    }

    /// `from` から `to` への、太さ `width` の線分。
    pub fn segment(
        from: Pos2,
        to: Pos2,
        width: f32,
        color: [f32; 3],
        alpha: f32,
        emit: f32,
    ) -> Self {
        Self {
            rect: [from.x, from.y, to.x, to.y],
            round: width / 2.0,
            kind: Kind::Line as u8 as f32,
            color,
            alpha,
            emit,
        }
    }

    /// 影か。
    pub fn is_shadow(&self) -> bool {
        self.kind == Kind::Shadow as u8 as f32
    }
}

/// ガラスの板 1 枚（後ろの地をぼかして透かし、縁を光らせ、外に影を落とす）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub rect: Rect,
    /// 角の丸みの半径。
    pub round: f32,
}

/// 面 1 つ（三角の帯。点を `[0, 1, 2]`・`[1, 2, 3]`… と 3 つずつ結ぶ）。後で、移りの図の幅の面に使う。
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub points: Vec<Pos2>,
    /// 色（gamma の値）と濃さ。
    pub color: [f32; 4],
}

/// 1 枚に描く物。替わった枚だけ、描き手が GPU に送り直す。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub instances: Vec<Instance>,
    /// 板は、多くとも [`crate::light::PANELS`] 枚（ほかは描かない）。
    pub panels: Vec<Panel>,
    pub areas: Vec<Area>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 形の大きさは、shader の 3 つの入力（vec4・vec4・vec3）と同じ 44 byte。
    #[test]
    fn 形_1_つは_44_byte() {
        assert_eq!(size_of::<Instance>(), 44);
        assert_eq!(size_of::<Instance>(), 11 * size_of::<f32>());
    }
}
