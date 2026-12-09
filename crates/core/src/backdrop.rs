//! The flowing cover backdrop: the song's cover, shrunk and blurred, sampled through a
//! slowly drifting field of simplex noise so its colours swirl, then given more colour,
//! a soft vignette and a little dither against banding. All in one fragment pass over a
//! tiny texture, so it's smooth at any refresh rate and costs next to nothing.
//! The idea follows Kawarp (MIT, Better Lyrics); this is our own GLSL.

use std::sync::Arc;
#[cfg(not(target_os = "ios"))]
use std::sync::Mutex;

#[cfg(not(target_os = "ios"))]
use eframe::egui_glow;
#[cfg(not(target_os = "ios"))]
use eframe::glow::{self, HasContext};

/// What one frame of the backdrop shows.
#[derive(Clone)]
pub struct Frame {
    /// The cover now, and the last one while it fades out.
    pub cur: Arc<egui::ColorImage>,
    pub prev: Option<Arc<egui::ColorImage>>,
    /// 0..1, how far `cur` has faded in over `prev`.
    pub blend: f32,
    pub time: f32,
    /// Extra zoom; the music's swell rides on this.
    pub zoom: f32,
    /// Brightness, 0..1 (lower behind text).
    pub dim: f32,
}

#[cfg(not(target_os = "ios"))]
struct Gl {
    program: glow::Program,
    vao: glow::VertexArray,
    tex: [glow::Texture; 2],
    /// Which images the two textures hold now (by address), so each is uploaded once.
    held: [usize; 2],
    loc: Vec<Option<glow::UniformLocation>>,
}

#[cfg(not(target_os = "ios"))]
const UNIFORMS: [&str; 7] = ["u_a", "u_b", "u_blend", "u_time", "u_zoom", "u_dim", "u_res"];

#[cfg(not(target_os = "ios"))]
/// `None` until first drawn; `Some(None)` if the GPU couldn't build it.
static GL: Mutex<Option<Option<Gl>>> = Mutex::new(None);

#[cfg(not(target_os = "ios"))]
const VERT: &str = r#"
OUT vec2 v_uv;
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  v_uv = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

#[cfg(not(target_os = "ios"))]
const FRAG: &str = r#"
precision highp float;
uniform sampler2D u_a;
uniform sampler2D u_b;
uniform float u_blend;
uniform float u_time;
uniform float u_zoom;
uniform float u_dim;
uniform vec2 u_res;
IN vec2 v_uv;
#if NEW_SHADER_INTERFACE
out vec4 frag_color;
#define OUTC frag_color
#define SAMPLE texture
#else
#define OUTC gl_FragColor
#define SAMPLE texture2D
#endif

// 2D simplex noise (Ashima Arts / Stefan Gustavson, MIT).
vec3 m289(vec3 x) { return x - floor(x / 289.0) * 289.0; }
vec2 m289(vec2 x) { return x - floor(x / 289.0) * 289.0; }
vec3 perm(vec3 x) { return m289((x * 34.0 + 1.0) * x); }
float noise(vec2 v) {
  const vec4 C = vec4(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
  vec2 i = floor(v + dot(v, C.yy));
  vec2 x0 = v - i + dot(i, C.xx);
  vec2 i1 = x0.x > x0.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
  vec4 x12 = x0.xyxy + C.xxzz;
  x12.xy -= i1;
  i = m289(i);
  vec3 p = perm(perm(i.y + vec3(0.0, i1.y, 1.0)) + i.x + vec3(0.0, i1.x, 1.0));
  vec3 m = max(0.5 - vec3(dot(x0, x0), dot(x12.xy, x12.xy), dot(x12.zw, x12.zw)), 0.0);
  m = m * m; m = m * m;
  vec3 x = 2.0 * fract(p * C.www) - 1.0;
  vec3 h = abs(x) - 0.5;
  vec3 a0 = x - floor(x + 0.5);
  m *= 1.79284291400159 - 0.85373472095314 * (a0 * a0 + h * h);
  vec3 g;
  g.x = a0.x * x0.x + h.x * x0.y;
  g.yz = a0.yz * x12.xz + h.yz * x12.yw;
  return 130.0 * dot(m, g);
}
float grain(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.zyx + 31.32);
  return fract((p.x + p.y) * p.z);
}

void main() {
  // Keep the picture square whatever the window's shape, and zoomed in past its edges.
  vec2 d = v_uv - 0.5;
  float aspect = u_res.x / max(u_res.y, 1.0);
  if (aspect > 1.0) d.y /= aspect; else d.x *= aspect;
  vec2 uv = d / (1.25 * u_zoom) + 0.5;

  float t = u_time * 0.06;
  float centre = 1.0 - smoothstep(0.0, 0.75, length(uv - 0.5));
  // A wide slow swirl, and a finer one drifting the other way.
  vec2 wide = vec2(noise(uv * 0.4 + vec2(t, t * 0.6)), noise(uv * 0.4 + vec2(-t * 0.7, t * 0.45) + 37.0));
  vec2 fine = vec2(noise(uv * 1.1 + vec2(t * 1.3, -t) + 91.0), noise(uv * 1.1 + vec2(-t, t * 1.2) + 13.0));
  vec2 w = clamp(uv + (wide * 0.6 + fine * 0.4) * centre * 0.9, 0.0, 1.0);

  vec3 c = mix(SAMPLE(u_b, w).rgb, SAMPLE(u_a, w).rgb, u_blend);
  vec2 e = v_uv - 0.5;
  c *= 1.0 - dot(e, e) * 0.35;
  float grey = dot(c, vec3(0.299, 0.587, 0.114));
  c = mix(vec3(grey), c, 1.45);
  c = clamp(c, 0.0, 1.0) * u_dim;
  c += (grain(vec3(floor(v_uv * u_res), floor(u_time * 30.0))) - 0.5) * (1.5 / 255.0);
  OUTC = vec4(c, 1.0);
}
"#;

#[cfg(not(target_os = "ios"))]
unsafe fn build(gl: &glow::Context) -> Result<Gl, String> {
    unsafe {
        let ver = egui_glow::ShaderVersion::get(gl);
        let head = format!(
            "{}\n#define NEW_SHADER_INTERFACE {}\n{}\n",
            ver.version_declaration(),
            ver.is_new_shader_interface() as i32,
            if ver.is_new_shader_interface() { "#define IN in\n#define OUT out" } else { "#define IN varying\n#define OUT varying" }
        );
        let program = gl.create_program()?;
        let mut shaders = vec![];
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{head}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        let vao = gl.create_vertex_array()?;
        let tex = [gl.create_texture()?, gl.create_texture()?];
        for t in tex {
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
        }
        let loc = UNIFORMS.iter().map(|n| gl.get_uniform_location(program, n)).collect();
        Ok(Gl { program, vao, tex, held: [0, 0], loc })
    }
}

#[cfg(not(target_os = "ios"))]
unsafe fn upload(gl: &glow::Context, tex: glow::Texture, img: &egui::ColorImage) {
    unsafe {
        let px: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            img.size[0] as i32,
            img.size[1] as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&px)),
        );
    }
}

/// How much to keep of a backdrop whose average brightness shows as `shown` (0..1), so
/// white text stays readable over bright covers: nothing is taken below the knee, and above
/// it the brightness eases toward a ceiling.
pub fn readable_dim(shown: f32) -> f32 {
    const KNEE: f32 = 0.2;
    const CEIL: f32 = 0.3;
    if !shown.is_finite() || shown <= KNEE {
        return 1.0;
    }
    let room = CEIL - KNEE;
    (KNEE + room * (1.0 - (-(shown - KNEE) / room).exp())) / shown
}

#[cfg(not(target_os = "ios"))]
/// Whether the GPU couldn't build the shader (then callers paint their old backdrop).
pub fn failed() -> bool {
    matches!(*GL.lock().unwrap(), Some(None))
}

#[cfg(not(target_os = "ios"))]
/// Paint `f` over `rect`. Needs the glow renderer; does nothing (and `failed` turns
/// true) where the shader can't be built.
pub fn paint(p: &egui::Painter, rect: egui::Rect, f: Frame) {
    let cb = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        let mut slot = GL.lock().unwrap();
        if slot.is_none() {
            *slot = Some(match unsafe { build(gl) } {
                Ok(g) => Some(g),
                Err(e) => {
                    eprintln!("flow backdrop: {e}");
                    None
                }
            });
        }
        let Some(Some(g)) = slot.as_mut() else { return };
        let prev = f.prev.clone().unwrap_or_else(|| f.cur.clone());
        let vp = info.viewport_in_pixels();
        unsafe {
            let keys = [Arc::as_ptr(&f.cur) as usize, Arc::as_ptr(&prev) as usize];
            // A texture may already hold what the other slot wants (the new song becomes the old).
            if g.held[0] != keys[0] && g.held[1] == keys[0] || g.held[1] != keys[1] && g.held[0] == keys[1] {
                g.tex.swap(0, 1);
                g.held.swap(0, 1);
            }
            for (k, img) in [(0, &f.cur), (1, &prev)] {
                if g.held[k] != keys[k] {
                    upload(gl, g.tex[k], img);
                    g.held[k] = keys[k];
                }
            }
            gl.use_program(Some(g.program));
            gl.bind_vertex_array(Some(g.vao));
            for k in 0..2 {
                gl.active_texture(glow::TEXTURE0 + k as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(g.tex[k]));
            }
            let l = &g.loc;
            gl.uniform_1_i32(l[0].as_ref(), 0);
            gl.uniform_1_i32(l[1].as_ref(), 1);
            gl.uniform_1_f32(l[2].as_ref(), f.blend);
            gl.uniform_1_f32(l[3].as_ref(), f.time);
            gl.uniform_1_f32(l[4].as_ref(), f.zoom);
            gl.uniform_1_f32(l[5].as_ref(), f.dim);
            gl.uniform_2_f32(l[6].as_ref(), vp.width_px as f32, vp.height_px as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.active_texture(glow::TEXTURE0);
        }
    });
    p.add(egui::PaintCallback { rect, callback: Arc::new(cb) });
}

// iOS draws with wgpu (Metal), where GL can't run: the same shader in WGSL.
#[cfg(target_os = "ios")]
#[path = "backdrop_wgpu.rs"]
pub mod wgpu_flow;

#[cfg(target_os = "ios")]
pub fn failed() -> bool {
    !wgpu_flow::ready()
}

#[cfg(target_os = "ios")]
pub fn paint(p: &egui::Painter, rect: egui::Rect, f: Frame) {
    wgpu_flow::paint(p, rect, f);
}
