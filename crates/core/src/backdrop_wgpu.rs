//! The flowing backdrop for the wgpu (Metal) renderer, used on iOS where there's no GL:
//! the same picture as the GL shader in `backdrop.rs`, in WGSL.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, RenderState, ScreenDescriptor};
use eframe::wgpu;

use super::Frame;

const SHADER: &str = r#"
struct U { blend: f32, time: f32, zoom: f32, dim: f32, res: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var ta: texture_2d<f32>;
@group(0) @binding(3) var tb: texture_2d<f32>;

struct V { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  var o: V;
  o.uv = vec2<f32>(p.x, 1.0 - p.y);
  o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
  return o;
}

// 2D simplex noise (Ashima Arts / Stefan Gustavson, MIT).
fn m289v3(x: vec3<f32>) -> vec3<f32> { return x - floor(x / 289.0) * 289.0; }
fn m289v2(x: vec2<f32>) -> vec2<f32> { return x - floor(x / 289.0) * 289.0; }
fn perm(x: vec3<f32>) -> vec3<f32> { return m289v3((x * 34.0 + 1.0) * x); }
fn noise(v: vec2<f32>) -> f32 {
  let C = vec4<f32>(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
  var i = floor(v + dot(v, C.yy));
  let x0 = v - i + dot(i, C.xx);
  let i1 = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), x0.x > x0.y);
  var x12 = x0.xyxy + C.xxzz;
  x12 = vec4<f32>(x12.xy - i1, x12.zw);
  i = m289v2(i);
  let p = perm(perm(i.y + vec3<f32>(0.0, i1.y, 1.0)) + i.x + vec3<f32>(0.0, i1.x, 1.0));
  var m = max(0.5 - vec3<f32>(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), vec3<f32>(0.0));
  m = m * m;
  m = m * m;
  let x = 2.0 * fract(p * C.www) - 1.0;
  let h = abs(x) - 0.5;
  let a0 = x - floor(x + 0.5);
  m = m * (1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h));
  let g = vec3<f32>(a0.x * x0.x + h.x * x0.y, a0.yz * x12.xz + h.yz * x12.yw);
  return 130.0 * dot(m, g);
}
fn grain(q: vec3<f32>) -> f32 {
  var p = fract(q * 0.1031);
  p = p + dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

@fragment fn fs(in: V) -> @location(0) vec4<f32> {
  var d = in.uv - 0.5;
  let aspect = u.res.x / max(u.res.y, 1.0);
  if (aspect > 1.0) { d.y = d.y / aspect; } else { d.x = d.x * aspect; }
  let uv = d / (1.25 * u.zoom) + 0.5;

  let t = u.time * 0.06;
  let centre = 1.0 - smoothstep(0.0, 0.75, length(uv - 0.5));
  let wide = vec2<f32>(noise(uv * 0.4 + vec2<f32>(t, t * 0.6)), noise(uv * 0.4 + vec2<f32>(-t * 0.7, t * 0.45) + 37.0));
  let fine = vec2<f32>(noise(uv * 1.1 + vec2<f32>(t * 1.3, -t) + 91.0), noise(uv * 1.1 + vec2<f32>(-t, t * 1.2) + 13.0));
  let w = clamp(uv + (wide * 0.6 + fine * 0.4) * centre * 0.9, vec2<f32>(0.0), vec2<f32>(1.0));

  var c = mix(textureSample(tb, samp, w).rgb, textureSample(ta, samp, w).rgb, u.blend);
  let e = in.uv - 0.5;
  c = c * (1.0 - dot(e, e) * 0.35);
  let grey = dot(c, vec3<f32>(0.299, 0.587, 0.114));
  c = mix(vec3<f32>(grey), c, 1.45);
  c = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)) * u.dim;
  c = c + (grain(vec3<f32>(floor(in.uv * u.res), floor(u.time * 30.0))) - 0.5) * (1.5 / 255.0);
  return vec4<f32>(c, 1.0);
}
"#;

/// The pipeline and what it draws with, kept in egui's callback resources.
struct Gpu {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// One set of settings per draw in a frame (the page's, and the player's over it):
    /// sharing one, both drew with the last written (the player's), and the page jumped
    /// to its own the moment the player was gone.
    uniforms: [wgpu::Buffer; 2],
    /// The two covers' textures and which images they hold (by address).
    tex: [Option<wgpu::TextureView>; 2],
    held: [usize; 2],
    bind: [Option<wgpu::BindGroup>; 2],
}

static READY: AtomicBool = AtomicBool::new(false);

/// Whether `init` has set the pipeline up.
pub fn ready() -> bool {
    READY.load(Ordering::Relaxed)
}

/// Builds the pipeline once, at start, for the window's format.
pub fn init(rs: &RenderState) {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("backdrop"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
    let tex_ty = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("backdrop"),
        entries: &[
            entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            entry(2, tex_ty),
            entry(3, tex_ty),
        ],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("backdrop"), bind_group_layouts: &[Some(&layout)], ..Default::default() });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("backdrop"),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("backdrop"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let buf = || device.create_buffer(&wgpu::BufferDescriptor { label: Some("backdrop"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let uniforms = [buf(), buf()];
    rs.renderer.write().callback_resources.insert(Gpu { pipeline, layout, sampler, uniforms, tex: [None, None], held: [0, 0], bind: [None, None] });
    READY.store(true, Ordering::Relaxed);
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, img: &egui::ColorImage) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: img.size[0] as u32, height: img.size[1] as u32, depth_or_array_layers: 1 };
    // Plain (not sRGB) RGBA, so the maths runs on the same numbers as the GL shader's.
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("backdrop cover"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let px: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &px,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: Some(size.height) },
        size,
    );
    t.create_view(&Default::default())
}

struct Draw {
    f: Frame,
    /// The rect's size in pixels.
    res: [f32; 2],
    /// Which of the frame's draws this is (its own settings).
    slot: usize,
}

impl CallbackTrait for Draw {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &ScreenDescriptor, _enc: &mut wgpu::CommandEncoder, res: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(g) = res.get_mut::<Gpu>() else { return Vec::new() };
        let f = &self.f;
        let prev = f.prev.clone().unwrap_or_else(|| f.cur.clone());
        let keys = [Arc::as_ptr(&f.cur) as usize, Arc::as_ptr(&prev) as usize];
        // A texture may already hold what the other slot wants (the new song becomes the old).
        if g.held[0] != keys[0] && g.held[1] == keys[0] || g.held[1] != keys[1] && g.held[0] == keys[1] {
            g.tex.swap(0, 1);
            g.held.swap(0, 1);
            g.bind = [None, None];
        }
        for (k, img) in [(0, &f.cur), (1, &prev)] {
            if g.held[k] != keys[k] || g.tex[k].is_none() {
                g.tex[k] = Some(upload(device, queue, img));
                g.held[k] = keys[k];
                g.bind = [None, None];
            }
        }
        if g.bind[self.slot].is_none() {
            let (Some(a), Some(b)) = (&g.tex[0], &g.tex[1]) else { return Vec::new() };
            g.bind[self.slot] = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("backdrop"),
                layout: &g.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: g.uniforms[self.slot].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&g.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(a) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(b) },
                ],
            }));
        }
        let u = [f.blend, f.time, f.zoom, f.dim, self.res[0], self.res[1], 0.0, 0.0];
        let bytes: Vec<u8> = u.iter().flat_map(|v| v.to_ne_bytes()).collect();
        queue.write_buffer(&g.uniforms[self.slot], 0, &bytes);
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &CallbackResources) {
        let Some(g) = res.get::<Gpu>() else { return };
        let Some(bind) = &g.bind[self.slot] else { return };
        pass.set_pipeline(&g.pipeline);
        pass.set_bind_group(0, bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Paint `f` over `rect` (needs `init` first).
pub fn paint(p: &egui::Painter, rect: egui::Rect, f: Frame) {
    let ppp = p.ctx().pixels_per_point();
    let res = [rect.width() * ppp, rect.height() * ppp];
    // The first draw of a frame takes slot 0, the next slot 1.
    static PASS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
    static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let pass = p.ctx().cumulative_pass_nr();
    let slot = if PASS.swap(pass, Ordering::Relaxed) == pass { COUNT.fetch_add(1, Ordering::Relaxed) + 1 } else { COUNT.store(0, Ordering::Relaxed); 0 };
    p.add(egui_wgpu::Callback::new_paint_callback(rect, Draw { f, res, slot: slot.min(1) }));
}
