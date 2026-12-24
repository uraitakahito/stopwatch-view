//! 段の並び（[`super::Plan`]）を GPU で動かす（wasm の時だけ）。eframe の wgpu（WebGPU。無ければ WebGL2）に、egui の paint
//! callback で描く。
//!
//! - 描き方は、起こす時に 1 度決める（[`Light::new`]）: 小数の絵（[`FORMAT`]）に描けて、混ぜて読めて、重ねて書けるなら
//!   [`GLASS`]、どれかができなければ [`PLAIN`]。
//! - 形と面を GPU に送るのは、描く物（[`Scene`]）が替わった枚だけ。buffer が足りなければ、2 の冪で取り直す。
//! - 自前の絵（[`Image`]）は、枠の画素の数に合わせて持ち、大きさが替わった時だけ作り直す。自前の絵に描く段は、描く物・枠の
//!   大きさ・画面の 1 点の画素の数のどれかが替わった枚だけ描き、ほかの枚は、egui の枠に描く段だけを描き直す。
use eframe::egui_wgpu::{self, wgpu};

use super::{AreaVertex, Draws, GLASS, Image, Onto, PLAIN, Pass, Plan, View, code, triangles};
use crate::scene::{Instance, Scene};

const LABEL: Option<&str> = Some("stopwatch-view の光");

/// 段が書く絵の、画素の形（[`Image`] の決まり）。
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// 初めに取る、形と面の角の buffer の大きさ（数）。
const FIRST_CAPACITY: usize = 1024;

/// 光の段の描き手。
pub(crate) struct Light {
    state: egui_wgpu::RenderState,
    plan: &'static Plan,
    /// 最後に GPU に送った物。
    sent: Option<Scene>,
}

impl Light {
    /// 描き方を決め、段を作る。
    pub(crate) fn new(state: &egui_wgpu::RenderState) -> Self {
        // WebGL2 では、小数の絵に描けるか（`EXT_color_buffer_float`）が環境で違う。
        let features = state.adapter.get_texture_format_features(FORMAT);
        let able = features.allowed_usages.contains(
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ) && features.flags.contains(
            wgpu::TextureFormatFeatureFlags::FILTERABLE
                | wgpu::TextureFormatFeatureFlags::BLENDABLE,
        );
        let plan = if able { &GLASS } else { &PLAIN };
        let stage = Stage::new(&state.device, state.target_format, plan);
        state.renderer.write().callback_resources.insert(stage);
        Self {
            state: state.clone(),
            plan,
            sent: None,
        }
    }

    /// 使っている描き方の名。
    pub(crate) fn plan_name(&self) -> &'static str {
        self.plan.name
    }

    /// 枠 `rect`（画面の全面）に `scene` を描く形（egui の paint callback）。替わっていれば、形と面を GPU に送る。
    pub(crate) fn draw(&mut self, scene: &Scene, rect: egui::Rect) -> egui::Shape {
        if self.sent.as_ref() != Some(scene) {
            // 影は、ほかの形より先に描く。
            let (mut instances, others): (Vec<Instance>, Vec<Instance>) =
                scene.instances.iter().partition(|i| i.is_shadow());
            instances.extend(others);
            let vertices = triangles(&scene.areas);
            let (device, queue) = (&self.state.device, &self.state.queue);
            let mut renderer = self.state.renderer.write();
            if let Some(stage) = renderer.callback_resources.get_mut::<Stage>() {
                stage.send(device, queue, &instances, &vertices);
            }
            self.sent = Some(scene.clone());
        }
        egui_wgpu::Callback::new_paint_callback(
            rect,
            Frame {
                view: View::new(&scene.panels),
            },
        )
        .into()
    }
}

/// 1 枚の描き（egui の paint callback）。
struct Frame {
    /// 板（枠の画素の数は、描く時に入れる）。
    view: View,
}

impl egui_wgpu::CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(stage) = resources.get_mut::<Stage>() {
            let size = screen.size_in_pixels;
            let mut view = self.view;
            view.size[..3].copy_from_slice(&[
                size[0] as f32,
                size[1] as f32,
                screen.pixels_per_point,
            ]);
            stage.prepare(device, queue, encoder, view, size);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(stage) = resources.get::<Stage>() {
            stage.paint(pass);
        }
    }
}

/// 段 1 つの、GPU に作った物。
struct Built {
    pass: Pass,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// 段が書く絵と、段ごとの読む絵の束。
struct Canvas {
    /// 描く枠の大きさ（画素）。
    size: [u32; 2],
    /// [`Image`] の番号の順（この描き方で使わない絵は無い）。
    images: Vec<Option<wgpu::TextureView>>,
    /// 段の並びの順。
    reads: Vec<wgpu::BindGroup>,
}

/// 数が増えると取り直す buffer。
struct Grown {
    buffer: wgpu::Buffer,
    capacity: usize,
    count: u32,
}

/// GPU に置く物。
struct Stage {
    passes: Vec<Built>,
    view: wgpu::Buffer,
    /// どの段も使う束（[`View`] と sampler）。
    shared: wgpu::BindGroup,
    instances: Grown,
    vertices: Grown,
    canvas: Option<Canvas>,
    /// 自前の絵に最後に描いた時の [`View`]。描く物を送り直すか絵を作り直すと無くなる。
    drawn: Option<View>,
}

impl Grown {
    fn new<T>(device: &wgpu::Device, capacity: usize) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: LABEL,
                size: (capacity * size_of::<T>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity,
            count: 0,
        }
    }

    /// `items` を送る（前の物は捨てる）。
    fn send<T: bytemuck::Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, items: &[T]) {
        if items.len() > self.capacity {
            *self = Self::new::<T>(device, items.len().next_power_of_two());
        }
        if !items.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(items));
        }
        self.count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    }
}

impl Built {
    /// `target` は、egui の枠の色の形。
    fn new(
        device: &wgpu::Device,
        shared: &wgpu::BindGroupLayout,
        target: wgpu::TextureFormat,
        pass: &Pass,
    ) -> Self {
        let label = Some(pass.name);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label,
            source: wgpu::ShaderSource::Wgsl(code(pass, target.is_srgb()).into()),
        });
        let entries: Vec<_> = (0u32..)
            .zip(pass.reads)
            .map(|(binding, _)| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label,
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(shared), Some(&layout)],
            immediate_size: 0,
        });
        let shape = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x3];
        let area = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let buffers = match pass.draws {
            Draws::Full => vec![],
            Draws::Shapes => vec![Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &shape,
            })],
            Draws::Areas => vec![Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<AreaVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &area,
            })],
        };
        let blend = match pass.onto {
            Onto::Cleared => None,
            Onto::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        };
        let color = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let targets: Vec<_> = match pass.writes {
            [] => vec![color(target)],
            writes => writes.iter().map(|_| color(FORMAT)).collect(),
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label,
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(pass.draws.vertex()),
                buffers: &buffers,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(pass.fragment),
                targets: &targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: match pass.draws {
                    Draws::Areas => wgpu::PrimitiveTopology::TriangleList,
                    Draws::Full | Draws::Shapes => wgpu::PrimitiveTopology::TriangleStrip,
                },
                ..Default::default()
            },
            // egui の枠は、深さを持たない（eframe の WebOptions の depth_buffer は 0 のまま）。
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pass: *pass,
            pipeline,
            layout,
        }
    }
}

impl Canvas {
    fn new(device: &wgpu::Device, passes: &[Built], size: [u32; 2]) -> Self {
        let images: Vec<_> = Image::ALL
            .into_iter()
            .map(|image| {
                if !passes.iter().any(|b| b.pass.writes.contains(&image)) {
                    return None;
                }
                let [width, height] = image.size(size);
                let view = device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: LABEL,
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: FORMAT,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default());
                Some(view)
            })
            .collect();
        let reads = passes
            .iter()
            .map(|built| {
                let entries: Vec<_> = (0u32..)
                    .zip(built.pass.reads)
                    .filter_map(|(binding, image)| {
                        images[*image as usize]
                            .as_ref()
                            .map(|view| wgpu::BindGroupEntry {
                                binding,
                                resource: wgpu::BindingResource::TextureView(view),
                            })
                    })
                    .collect();
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(built.pass.name),
                    layout: &built.layout,
                    entries: &entries,
                })
            })
            .collect();
        Self {
            size,
            images,
            reads,
        }
    }
}

impl Drop for Canvas {
    /// WebGPU では、手放しただけの絵は、ブラウザが片付けるまで GPU に残る（枠の大きさを引いて替える間に積もる）ので、すぐ消す。
    fn drop(&mut self) {
        for view in self.images.iter().flatten() {
            view.texture().destroy();
        }
    }
}

impl Stage {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat, plan: &'static Plan) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: LABEL,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: LABEL,
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shared = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: LABEL,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            passes: plan
                .passes
                .iter()
                .map(|pass| Built::new(device, &layout, target, pass))
                .collect(),
            view,
            shared,
            instances: Grown::new::<Instance>(device, FIRST_CAPACITY),
            vertices: Grown::new::<AreaVertex>(device, FIRST_CAPACITY),
            canvas: None,
            drawn: None,
        }
    }

    /// 形と面の角を送る（前の物は捨てる）。
    fn send(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[Instance],
        vertices: &[AreaVertex],
    ) {
        self.instances.send(device, queue, instances);
        self.vertices.send(device, queue, vertices);
        self.drawn = None;
    }

    /// 毎枚送る値を送り、替わっていれば、egui の枠に描く段の前までの段を、自前の絵に描く。
    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: View,
        size: [u32; 2],
    ) {
        // 枠がつぶれている間は描かない（大きさ 0 の絵は作れない）。
        if size.contains(&0) {
            self.canvas = None;
            return;
        }
        self.canvas.take_if(|canvas| canvas.size != size);
        if self.canvas.is_none() {
            self.canvas = Some(Canvas::new(device, &self.passes, size));
            self.drawn = None;
        }
        if self.drawn == Some(view) {
            return;
        }
        self.drawn = Some(view);
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
        let Some(canvas) = &self.canvas else {
            return;
        };
        for (k, built) in self.passes.iter().enumerate() {
            if built.pass.writes.is_empty() {
                continue;
            }
            let load = match built.pass.onto {
                Onto::Cleared => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                Onto::Over => wgpu::LoadOp::Load,
            };
            let colors: Vec<_> = built
                .pass
                .writes
                .iter()
                .map(|image| {
                    canvas.images[*image as usize].as_ref().map(|view| {
                        wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load,
                                store: wgpu::StoreOp::Store,
                            },
                        }
                    })
                })
                .collect();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(built.pass.name),
                color_attachments: &colors,
                ..Default::default()
            });
            self.run(k, canvas, &mut pass);
        }
    }

    /// 段 `k` を描く。
    fn run(&self, k: usize, canvas: &Canvas, pass: &mut wgpu::RenderPass<'_>) {
        let built = &self.passes[k];
        let grown = match built.pass.draws {
            Draws::Full => None,
            Draws::Shapes => Some(&self.instances),
            Draws::Areas => Some(&self.vertices),
        };
        if grown.is_some_and(|g| g.count == 0) {
            return;
        }
        pass.set_pipeline(&built.pipeline);
        pass.set_bind_group(0, &self.shared, &[]);
        pass.set_bind_group(1, &canvas.reads[k], &[]);
        match (built.pass.draws, grown) {
            (Draws::Shapes, Some(g)) => {
                pass.set_vertex_buffer(0, g.buffer.slice(..));
                pass.draw(0..4, 0..g.count);
            }
            (Draws::Areas, Some(g)) => {
                pass.set_vertex_buffer(0, g.buffer.slice(..));
                pass.draw(0..g.count, 0..1);
            }
            _ => pass.draw(0..4, 0..1),
        }
    }

    /// egui の枠に描く段を描く。
    fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(canvas) = &self.canvas {
            for (k, built) in self.passes.iter().enumerate() {
                if built.pass.writes.is_empty() {
                    self.run(k, canvas, pass);
                }
            }
        }
    }
}
