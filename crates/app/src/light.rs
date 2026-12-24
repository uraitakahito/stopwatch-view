//! 見た目「ガラスと光」の描き方。地・板・形を、いくつもの段に分けて GPU で描く（段 = 「どの絵を読み、どの shader で、どの絵に
//! 書くか」）。字は描かない（egui が、段の上に描く。字はにじませない）。
//!
//! - ここに在るのは、段の並び（[`Plan`]）・絵の大きさ（[`Image::size`]）・shader の字（[`code`]）・毎枚送る値（[`View`]）だけで、
//!   どれもただの値。だから native の試験が、shader の書き誤りと、段と shader の食い違いを見つける（書き誤った shader は、
//!   ブラウザでは誤りを出さずに空の絵になることがある）。GPU に渡して動かすのは `run`（wasm の時だけ）。
//! - 描く物は [`crate::scene::Scene`]（形・板・面）。位置は egui の点で、shader が画素に直す。
//! - [`GLASS`]: 地を半分の大きさに描いて 3 度ぼかし、板（ガラス）はそれを透かす。形は小数の絵に描き、1 を越えて明るい所を
//!   半分と 4 分の 1 の大きさでぼかして足す（にじみ）。
//! - [`PLAIN`]: 小数の絵（[`Image`]）に描けない・混ぜて読めない環境の物。自前の絵を持たず、egui の枠へじかに描く（にじみと
//!   ぼかしは無く、板は平らな半透明の面）。
//! - 描くのは、描く物か枠の大きさが替わった枚だけ（替わらない間は、egui も描き直さない）。
#[cfg(target_arch = "wasm32")]
mod run;

#[cfg(target_arch = "wasm32")]
pub(crate) use run::Light;

use crate::scene::Panel;

/// 板の数の上限（`light/view.wgsl` の `View` の並びの長さ）。
pub const PANELS: usize = 24;

/// 段が書き、後の段が読む絵。画素の形は、どれも小数の 4 つの値（16 bit ずつ。1 画素 8 byte）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Image {
    /// 形まで描いた絵（光の量。1 を越えうる）。
    Scene,
    /// 半分の大きさの絵 2 枚。地のぼかしとにじみが、交互に書いて使い回す。
    Half1,
    Half2,
    /// 4 分の 1 の大きさの絵 2 枚（広いにじみ）。
    Quarter1,
    Quarter2,
}

impl Image {
    /// みな（[`Image`] の番号の順）。
    pub(crate) const ALL: [Self; 5] = [
        Self::Scene,
        Self::Half1,
        Self::Half2,
        Self::Quarter1,
        Self::Quarter2,
    ];

    /// 大きさ（画素）。`frame` は描く枠。
    pub(crate) fn size(self, frame: [u32; 2]) -> [u32; 2] {
        let shrunk = |times: u32| frame.map(|x| x.div_ceil(1 << times));
        match self {
            Self::Scene => frame,
            Self::Half1 | Self::Half2 => shrunk(1),
            Self::Quarter1 | Self::Quarter2 => shrunk(2),
        }
    }
}

/// 段が描く物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Draws {
    /// 枠の全面を 1 枚で（vertex の入口は `vs_full`）。
    Full,
    /// 形ごとに四角 1 枚（vertex の入口は `vs_shape`。入力は [`crate::scene::Instance`]）。
    Shapes,
    /// 面の三角（vertex の入口は `vs_area`。入力は [`AreaVertex`]）。
    Areas,
}

impl Draws {
    /// vertex の入口の名。
    pub(crate) fn vertex(self) -> &'static str {
        match self {
            Self::Full => "vs_full",
            Self::Shapes => "vs_shape",
            Self::Areas => "vs_area",
        }
    }
}

/// 段が、書く絵をどう扱うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Onto {
    /// 消してから書く（egui の枠なら、混ぜずに置き替える）。
    Cleared,
    /// 前の段が書いた物の上に、濃さで重ねる（色は濃さを掛けた値で出す）。
    Over,
}

/// 段 1 つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pass {
    pub(crate) name: &'static str,
    /// shader の字（[`code`] が、どの段も使う物を前に足す）。
    pub(crate) shader: &'static str,
    pub(crate) draws: Draws,
    /// fragment の入口の名。
    pub(crate) fragment: &'static str,
    /// 読む絵（並びの番号が、shader の `@group(1) @binding(番号)`）。
    pub(crate) reads: &'static [Image],
    /// 書く絵（並びの番号が、shader の `@location(番号)`）。空なら、egui の枠に描く。
    pub(crate) writes: &'static [Image],
    pub(crate) onto: Onto,
}

/// 描き方 1 つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Plan {
    /// 名（測る入口が、どちらで描いているかを出す）。
    pub(crate) name: &'static str,
    /// 段の並び。egui の枠に描く段（[`Pass::writes`] が空）は、終わりにまとめる。
    pub(crate) passes: &'static [Pass],
}

/// 枠の全面を 1 枚で描く段の、よくある形。
const FULL_SCREEN: Pass = Pass {
    name: "",
    shader: "",
    draws: Draws::Full,
    fragment: "",
    reads: &[],
    writes: &[],
    onto: Onto::Cleared,
};

/// 地のぼかし（1 度の幅は 8 点）。
const BACK_BLUR: &str = concat!("const SPREAD = 8.0;\n", include_str!("light/blur.wgsl"));
/// にじみの、半分の大きさでのぼかし（4.8 点）と、4 分の 1 の大きさでのぼかし（12.8 点）。
const NEAR_BLUR: &str = concat!("const SPREAD = 4.8;\n", include_str!("light/blur.wgsl"));
const FAR_BLUR: &str = concat!("const SPREAD = 12.8;\n", include_str!("light/blur.wgsl"));

/// 横にぼかす段と、縦にぼかす段。
const fn across(shader: &'static str, reads: &'static [Image], writes: &'static [Image]) -> Pass {
    Pass {
        name: "横のぼかし",
        shader,
        fragment: "fs_across",
        reads,
        writes,
        ..FULL_SCREEN
    }
}
const fn down(shader: &'static str, reads: &'static [Image], writes: &'static [Image]) -> Pass {
    Pass {
        name: "縦のぼかし",
        shader,
        fragment: "fs_down",
        reads,
        writes,
        ..FULL_SCREEN
    }
}

const BACK: Pass = Pass {
    name: "地",
    shader: include_str!("light/back.wgsl"),
    fragment: "fs_back",
    ..FULL_SCREEN
};

const AREAS: Pass = Pass {
    name: "面",
    shader: include_str!("light/area.wgsl"),
    draws: Draws::Areas,
    fragment: "fs_area",
    onto: Onto::Over,
    ..FULL_SCREEN
};

const SHAPES: Pass = Pass {
    name: "形",
    shader: include_str!("light/shape.wgsl"),
    draws: Draws::Shapes,
    fragment: "fs_shape",
    onto: Onto::Over,
    ..FULL_SCREEN
};

const H1: &[Image] = &[Image::Half1];
const H2: &[Image] = &[Image::Half2];

/// ガラスと光: 地をぼかして板に透かし、明るい形をにじませる。
pub(crate) const GLASS: Plan = Plan {
    name: "ガラスと光",
    passes: &[
        Pass { writes: H1, ..BACK },
        across(BACK_BLUR, H1, H2),
        down(BACK_BLUR, H2, H1),
        across(BACK_BLUR, H1, H2),
        down(BACK_BLUR, H2, H1),
        across(BACK_BLUR, H1, H2),
        down(BACK_BLUR, H2, H1),
        Pass {
            name: "板",
            shader: include_str!("light/glass.wgsl"),
            fragment: "fs_glass",
            reads: H1,
            writes: &[Image::Scene],
            ..FULL_SCREEN
        },
        Pass {
            writes: &[Image::Scene],
            ..AREAS
        },
        Pass {
            writes: &[Image::Scene],
            ..SHAPES
        },
        Pass {
            name: "明るい所",
            shader: include_str!("light/bright.wgsl"),
            fragment: "fs_bright",
            reads: &[Image::Scene],
            writes: H1,
            ..FULL_SCREEN
        },
        across(NEAR_BLUR, H1, H2),
        down(NEAR_BLUR, H2, H1),
        across(NEAR_BLUR, H1, H2),
        down(NEAR_BLUR, H2, H1),
        across(FAR_BLUR, H1, &[Image::Quarter1]),
        down(FAR_BLUR, &[Image::Quarter1], &[Image::Quarter2]),
        Pass {
            name: "合わせ",
            shader: include_str!("light/show.wgsl"),
            fragment: "fs_show",
            reads: &[Image::Scene, Image::Half1, Image::Quarter2],
            ..FULL_SCREEN
        },
    ],
};

/// 光なし: egui の枠へじかに、地・平らな板・面・形を描く。
pub(crate) const PLAIN: Plan = Plan {
    name: "光なし",
    passes: &[
        BACK,
        Pass {
            name: "板（平ら）",
            shader: include_str!("light/flat.wgsl"),
            fragment: "fs_flat",
            onto: Onto::Over,
            ..FULL_SCREEN
        },
        AREAS,
        SHAPES,
    ],
};

/// 段 `pass` の shader の字: どの段も使う物に、色の出し方（egui の枠が sRGB の形か: `srgb`）と、その段の物を続ける。
pub(crate) fn code(pass: &Pass, srgb: bool) -> String {
    let linear = srgb && pass.writes.is_empty();
    format!(
        "{}const LINEAR_OUT = {linear};\n{}",
        include_str!("light/view.wgsl"),
        pass.shader
    )
}

/// 毎枚送る値（`light/view.wgsl` の `View` と同じ並び）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub(crate) struct View {
    /// 描く枠の幅と高さ（画素）・画面の 1 点の画素の数・板の数。
    pub(crate) size: [f32; 4],
    /// 板の左上の x・y と、幅・高さ（点）。
    panels: [[f32; 4]; PANELS],
    /// 板の角の丸みの半径（点。4 枚ずつ）。
    rounds: [[f32; 4]; PANELS / 4],
}

impl View {
    /// 板から作る（[`PANELS`] 枚より後は描かない）。枠の画素の数（`size` の初めの 3 つ）は、描く時に入れる。
    pub(crate) fn new(panels: &[Panel]) -> Self {
        let mut view = Self {
            size: [0.0; 4],
            panels: [[0.0; 4]; PANELS],
            rounds: [[0.0; 4]; PANELS / 4],
        };
        let shown = &panels[..panels.len().min(PANELS)];
        for (k, panel) in shown.iter().enumerate() {
            let r = panel.rect;
            view.panels[k] = [r.min.x, r.min.y, r.width(), r.height()];
            view.rounds[k / 4][k % 4] = panel.round;
        }
        view.size[3] = shown.len() as f32;
        view
    }
}

/// 面の三角の角 1 つ（GPU に送る形。`light/area.wgsl` の `vs_area` の入力と同じ並び）。
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub(crate) struct AreaVertex {
    /// 位置（点）。
    pub(crate) at: [f32; 2],
    /// 色（gamma の値）と濃さ。
    pub(crate) color: [f32; 4],
}

/// 面（三角の帯）を、三角を 3 つの角ずつ並べた形にする（どの面も 1 度の draw で描ける）。
pub(crate) fn triangles(areas: &[crate::scene::Area]) -> Vec<AreaVertex> {
    areas
        .iter()
        .flat_map(|area| {
            area.points.windows(3).flatten().map(|p| AreaVertex {
                at: [p.x, p.y],
                color: area.color,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use naga::back::glsl;
    use naga::proc::{BoundsCheckPolicies, Layouter};
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use naga::{Binding, ShaderStage, TypeInner};

    use super::*;
    use crate::scene::Instance;

    /// 描き方を、みな。
    const PLANS: [Plan; 2] = [GLASS, PLAIN];

    /// wgpu が使う naga で、WGSL を読んで確かめる。
    fn read(pass: &Pass, srgb: bool) -> (naga::Module, naga::valid::ModuleInfo) {
        let code = code(pass, srgb);
        let module = naga::front::wgsl::parse_str(&code)
            .unwrap_or_else(|e| panic!("{}: {}", pass.name, e.emit_to_string(&code)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}: {}", pass.name, e.emit_to_string(&code)));
        (module, info)
    }

    fn passes() -> impl Iterator<Item = (&'static str, &'static Pass)> {
        PLANS
            .iter()
            .flat_map(|plan| plan.passes.iter().map(move |p| (plan.name, p)))
    }

    #[test]
    fn shader_は_webgpu_として正しく_webgl2_にも変えられる() {
        for ((plan, pass), srgb) in passes().flat_map(|p| [(p, false), (p, true)]) {
            let (module, info) = read(pass, srgb);
            for (stage, name) in [
                (ShaderStage::Vertex, pass.draws.vertex()),
                (ShaderStage::Fragment, pass.fragment),
            ] {
                let options = glsl::Options {
                    version: glsl::Version::Embedded {
                        version: 300,
                        is_webgl: true,
                    },
                    ..Default::default()
                };
                let pipeline = glsl::PipelineOptions {
                    shader_stage: stage,
                    entry_point: name.to_owned(),
                    multiview: None,
                };
                let mut out = String::new();
                glsl::Writer::new(
                    &mut out,
                    &module,
                    &info,
                    &options,
                    &pipeline,
                    BoundsCheckPolicies::default(),
                )
                .and_then(|mut w| w.write())
                .unwrap_or_else(|e| panic!("{plan} の {} の {name}: {e}", pass.name));
                assert!(out.contains("void main()"), "{plan} の {}", pass.name);
            }
        }
    }

    /// 段が読む絵・書く絵の数と、shader の受ける絵・出す値の数が同じ（違えば、GPU の側で pipeline を作れない）。
    #[test]
    fn 段の表と_shader_の読み書きがそろっている() {
        for (plan, pass) in passes() {
            let (module, info) = read(pass, false);
            let k = module
                .entry_points
                .iter()
                .position(|e| e.name == pass.fragment)
                .unwrap_or_else(|| panic!("{plan} の {}: {}", pass.name, pass.fragment));
            let (entry, at) = (&module.entry_points[k], info.get_entry_point(k));
            let mut read: Vec<u32> = module
                .global_variables
                .iter()
                .filter(|(handle, _)| !at[*handle].is_empty())
                .filter_map(|(_, v)| v.binding.as_ref())
                .filter(|b| b.group == 1)
                .map(|b| b.binding)
                .collect();
            read.sort_unstable();
            let want: Vec<u32> = (0..pass.reads.len() as u32).collect();
            assert_eq!(read, want, "{plan} の {}: 読む絵", pass.name);
            let outs = entry.function.result.as_ref().map_or(0, |result| {
                match &module.types[result.ty].inner {
                    TypeInner::Struct { members, .. } => members
                        .iter()
                        .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
                        .count(),
                    _ => 1,
                }
            });
            assert_eq!(
                outs,
                pass.writes.len().max(1),
                "{plan} の {}: 書く絵",
                pass.name
            );
        }
    }

    /// どの段も、前の段が書いた絵だけを読み、自分の書く絵を読まない。重ねる段は、前の段が書いた絵に重ねる。egui の枠に描く
    /// 段は終わりにまとまり、自前の絵を持つ描き方は、終わりの 1 段だけが枠に描く。
    #[test]
    fn 段は_前の段の書いた絵だけを読む() {
        for Plan { name, passes } in PLANS {
            let mut written: Vec<Image> = Vec::new();
            let mut on_frame = false;
            for pass in passes {
                for image in pass.reads {
                    assert!(
                        written.contains(image),
                        "{name} の {}: {image:?}",
                        pass.name
                    );
                    assert!(!pass.writes.contains(image), "{name} の {}", pass.name);
                }
                if pass.onto == Onto::Over {
                    for image in pass.writes {
                        assert!(
                            written.contains(image),
                            "{name} の {}: {image:?}",
                            pass.name
                        );
                    }
                }
                if on_frame {
                    assert!(pass.writes.is_empty(), "{name} の {}", pass.name);
                }
                on_frame = pass.writes.is_empty();
                written.extend(pass.writes);
            }
            assert!(on_frame, "{name}");
            let frame = passes.iter().filter(|p| p.writes.is_empty()).count();
            assert!(written.is_empty() || frame == 1, "{name}");
            // 枠に初めに描く段は、枠を置き替える（egui が前に描いた物を残さない）。
            let first = passes.iter().find(|p| p.writes.is_empty()).unwrap();
            assert_eq!(first.onto, Onto::Cleared, "{name}");
        }
        for (k, image) in Image::ALL.into_iter().enumerate() {
            assert_eq!(image as usize, k);
        }
    }

    /// GPU に持つ絵の量（MB）。4K の画面いっぱいで見る。段や絵を足す時に、増えた量に気づくための物。
    #[test]
    fn 絵の量は_4k_の画面でも_決めた量に収まる() {
        for (plan, most) in PLANS.into_iter().zip([110, 0]) {
            let bytes: usize = Image::ALL
                .into_iter()
                .filter(|image| plan.passes.iter().any(|p| p.writes.contains(image)))
                .map(|image| {
                    let [w, h] = image.size([3840, 2160]).map(|x| x as usize);
                    // 小数の 4 つの値（16 bit ずつ）。
                    w * h * 8
                })
                .sum();
            let mb = bytes / 1_000_000;
            assert!(mb <= most, "{}: {mb} MB", plan.name);
        }
    }

    #[test]
    fn 毎枚送る値の大きさは_shader_と同じ() {
        let (module, _) = read(&PLAIN.passes[0], false);
        let mut layouter = Layouter::default();
        layouter.update(module.to_ctx()).unwrap();
        let (view, _) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("View"))
            .unwrap();
        assert_eq!(layouter[view].size as usize, size_of::<View>());
    }

    /// 形と面の角の vertex の入力は、送る型（[`Instance`]・[`AreaVertex`]）の f32 の数と同じで、番号が 0 から続く。
    #[test]
    fn 形と面の入力は_送る型と同じ並び() {
        for (draws, floats) in [
            (Draws::Shapes, size_of::<Instance>() / 4),
            (Draws::Areas, size_of::<AreaVertex>() / 4),
        ] {
            let pass = passes().map(|(_, p)| p).find(|p| p.draws == draws).unwrap();
            let (module, _) = read(pass, false);
            let entry = module
                .entry_points
                .iter()
                .find(|e| e.name == draws.vertex())
                .unwrap();
            let mut locations = Vec::new();
            let mut count = 0;
            for argument in &entry.function.arguments {
                if let Some(Binding::Location { location, .. }) = argument.binding {
                    locations.push(location);
                    count += match module.types[argument.ty].inner {
                        TypeInner::Vector { size, .. } => size as usize,
                        _ => 1,
                    };
                }
            }
            locations.sort_unstable();
            assert_eq!(locations, (0..locations.len() as u32).collect::<Vec<_>>());
            assert_eq!(count, floats, "{}", draws.vertex());
        }
    }

    #[test]
    fn 面は_帯の_3_つずつの三角になる() {
        let area = crate::scene::Area {
            points: (0..4).map(|k| egui::pos2(k as f32, 0.0)).collect(),
            color: [1.0; 4],
        };
        let at: Vec<f32> = triangles(&[area]).iter().map(|v| v.at[0]).collect();
        assert_eq!(at, [0.0, 1.0, 2.0, 1.0, 2.0, 3.0]);
    }
}
