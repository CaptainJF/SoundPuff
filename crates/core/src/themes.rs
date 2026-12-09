//! Themes: one pick sets the whole look at once — the page and text colours, the accent and
//! its gradient, what's behind the lists (the playing song's art, or a still wash of colour),
//! the sidebar's tint, a glow on the accent, and how the sung lyric line stands out.
//! Everything a theme can do is a field here, open to all of them; no code asks for one by
//! name. The first, "Puff", is the app's own look, which keeps the light/dark switch and the
//! dark palettes; the others bring their own colours.

use egui::{Color32, Mesh, Painter, Pos2, Rect, pos2, vec2};

/// A soft round patch of colour on the backdrop: where (0–1 across and down the window),
/// how far it reaches (as a share of the window's diagonal) and its colour (alpha = strength).
#[derive(Clone, Copy)]
pub struct Blob {
    pub at: (f32, f32),
    pub reach: f32,
    pub col: (u8, u8, u8, u8),
}

pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    /// Light page with dark text.
    pub light: bool,
    pub bg: (u8, u8, u8),
    pub menu: (u8, u8, u8),
    pub text: (u8, u8, u8),
    pub dim: (u8, u8, u8),
    pub faint: (u8, u8, u8),
    pub accent: u32,
    pub accent2: u32,
    pub gradient: bool,
    /// The playing song's art behind the lists, and how much it's veiled there (0–255);
    /// None for no art, the wash only.
    pub cover: Option<u8>,
    /// The same, behind now playing.
    pub np_cover: Option<u8>,
    /// From the top of the window to the bottom, over the page colour (alpha = strength).
    pub wash: Option<((u8, u8, u8, u8), (u8, u8, u8, u8))>,
    pub blobs: &'static [Blob],
    /// How much the sidebar is shaded over the backdrop (0–255).
    pub side: u8,
    /// Accent bars and discs give off light.
    pub glow: bool,
    /// The sung lyric line: size (1 = as is), and its glow in the accent's colour.
    pub lyr_scale: f32,
    pub lyr_accent_glow: bool,
    /// The cover backdrop flows (GPU shader) instead of drifting.
    pub flow: bool,
}

pub const PUFF: usize = 0;

pub const ALL: [Theme; 9] = [
    Theme {
        key: "puff",
        name: "Puff",
        blurb: "いつもの SoundPuff",
        light: false,
        bg: (12, 10, 14),
        menu: (30, 27, 34),
        text: (242, 240, 245),
        dim: (178, 172, 186),
        faint: (130, 124, 140),
        accent: 0xFF5500,
        accent2: 0xFF3D8B,
        gradient: false,
        cover: Some(165),
        np_cover: Some(80),
        wash: None,
        blobs: &[],
        side: 70,
        glow: false,
        lyr_scale: 1.0,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "neon",
        name: "Midnight Neon",
        blurb: "真っ黒にシアンとマゼンタが光る",
        light: false,
        bg: (5, 5, 10),
        menu: (18, 18, 30),
        text: (232, 247, 255),
        dim: (150, 170, 190),
        faint: (100, 115, 135),
        accent: 0x00E5FF,
        accent2: 0xFF2BD6,
        gradient: true,
        cover: None,
        np_cover: Some(150),
        wash: None,
        blobs: &[Blob { at: (0.95, 0.0), reach: 0.55, col: (255, 43, 214, 46) }, Blob { at: (0.0, 1.0), reach: 0.5, col: (0, 229, 255, 40) }],
        side: 60,
        glow: true,
        lyr_scale: 1.08,
        lyr_accent_glow: true,
        flow: true,
    },
    Theme {
        key: "sakura",
        name: "Sakura",
        blurb: "やわらかい桜色",
        light: true,
        bg: (255, 245, 248),
        menu: (255, 255, 255),
        text: (74, 43, 54),
        dim: (138, 96, 110),
        faint: (176, 136, 150),
        accent: 0xFF6F9C,
        accent2: 0xFFB3C8,
        gradient: true,
        cover: None,
        np_cover: Some(170),
        wash: None,
        blobs: &[Blob { at: (1.0, 0.0), reach: 0.5, col: (255, 190, 212, 150) }, Blob { at: (0.1, 0.95), reach: 0.35, col: (255, 214, 226, 110) }],
        side: 40,
        glow: false,
        lyr_scale: 1.0,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "forest",
        name: "Forest",
        blurb: "深い緑とクリーム色",
        light: false,
        bg: (19, 32, 26),
        menu: (30, 48, 39),
        text: (243, 236, 216),
        dim: (190, 184, 160),
        faint: (138, 138, 118),
        accent: 0x8FD16A,
        accent2: 0xE3C56B,
        gradient: false,
        cover: Some(215),
        np_cover: Some(120),
        wash: Some(((29, 51, 39, 200), (19, 32, 26, 0))),
        blobs: &[],
        side: 60,
        glow: false,
        lyr_scale: 1.0,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "vinyl",
        name: "Vinyl",
        blurb: "レコード屋の茶色とベージュ",
        light: false,
        bg: (42, 31, 24),
        menu: (58, 44, 34),
        text: (245, 230, 204),
        dim: (196, 176, 148),
        faint: (146, 128, 104),
        accent: 0xE8A04C,
        accent2: 0xC0583A,
        gradient: true,
        cover: None,
        np_cover: Some(140),
        wash: Some(((60, 42, 30, 160), (28, 20, 15, 200))),
        blobs: &[Blob { at: (1.05, 0.5), reach: 0.45, col: (232, 160, 76, 22) }],
        side: 50,
        glow: false,
        lyr_scale: 0.95,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "glass",
        name: "Glass",
        blurb: "ジャケットの色を大きく背景に",
        light: false,
        bg: (20, 16, 30),
        menu: (44, 38, 60),
        text: (255, 255, 255),
        dim: (215, 210, 228),
        faint: (165, 160, 182),
        accent: 0xFFFFFF,
        accent2: 0xFFD1F0,
        gradient: false,
        cover: Some(95),
        np_cover: Some(45),
        wash: None,
        blobs: &[],
        side: 45,
        glow: true,
        lyr_scale: 1.12,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "paper",
        name: "Paper",
        blurb: "白と黒だけのシンプル",
        light: true,
        bg: (250, 250, 247),
        menu: (255, 255, 255),
        text: (17, 17, 17),
        dim: (80, 80, 80),
        faint: (130, 130, 130),
        accent: 0x111111,
        accent2: 0x555555,
        gradient: false,
        cover: None,
        np_cover: None,
        wash: None,
        blobs: &[],
        side: 18,
        glow: false,
        lyr_scale: 1.0,
        lyr_accent_glow: false,
        flow: true,
    },
    Theme {
        key: "ocean",
        name: "Ocean",
        blurb: "紺から青緑へのグラデーション",
        light: false,
        bg: (8, 24, 43),
        menu: (20, 40, 64),
        text: (230, 244, 255),
        dim: (160, 188, 210),
        faint: (110, 138, 162),
        accent: 0x2EE6C8,
        accent2: 0x2E7BFF,
        gradient: true,
        cover: None,
        np_cover: Some(130),
        wash: Some(((13, 43, 74, 255), (6, 58, 63, 255))),
        blobs: &[],
        side: 60,
        glow: false,
        lyr_scale: 1.0,
        lyr_accent_glow: true,
        flow: true,
    },
    Theme {
        key: "flow",
        name: "Flow",
        blurb: "ジャケットの色がゆっくり流れる",
        light: false,
        bg: (16, 16, 18),
        menu: (30, 30, 32),
        text: (255, 255, 255),
        dim: (218, 218, 224),
        faint: (165, 165, 172),
        accent: 0xFFFFFF,
        accent2: 0xD8D8E0,
        gradient: false,
        cover: Some(150),
        np_cover: Some(80),
        wash: None,
        blobs: &[],
        side: 40,
        glow: false,
        lyr_scale: 1.12,
        lyr_accent_glow: false,
        flow: true,
    },
];

static CURRENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(PUFF);

pub fn set(i: usize) {
    CURRENT.store(i.min(ALL.len() - 1), std::sync::atomic::Ordering::Relaxed);
}
pub fn index() -> usize {
    CURRENT.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn current() -> &'static Theme {
    &ALL[index()]
}
/// The theme with its own colours, if one is on (not Puff).
pub fn custom() -> Option<&'static Theme> {
    (index() != PUFF).then(current)
}
pub fn by_key(k: &str) -> Option<usize> {
    ALL.iter().position(|t| t.key == k)
}

fn c4(c: (u8, u8, u8, u8)) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}

/// The theme's still colour over `r`: the wash top to bottom, then its blobs.
pub fn paint_wash(t: &Theme, p: &Painter, r: Rect) {
    if let Some((top, bot)) = t.wash {
        let (a, b) = (c4(top), c4(bot));
        let mut m = Mesh::default();
        m.colored_vertex(r.left_top(), a);
        m.colored_vertex(r.right_top(), a);
        m.colored_vertex(r.right_bottom(), b);
        m.colored_vertex(r.left_bottom(), b);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(m);
    }
    let diag = r.size().length();
    for b in t.blobs {
        blob(p, pos2(r.left() + r.width() * b.at.0, r.top() + r.height() * b.at.1), diag * b.reach, c4(b.col));
    }
}

/// A round patch fading from `col` at its middle to nothing at `rad`.
fn blob(p: &Painter, c: Pos2, rad: f32, col: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, col);
    let n = 64;
    // Two rings so the fall-off is soft rather than a straight cone.
    let mid = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (col.a() as f32 * 0.35) as u8);
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        m.colored_vertex(c + d * rad * 0.5, mid);
        m.colored_vertex(c + d * rad, Color32::TRANSPARENT);
    }
    for i in 0..n {
        let (k, k2) = (1 + i * 2, 1 + (i + 1) * 2);
        m.add_triangle(0, k, k2);
        m.add_triangle(k, k + 1, k2 + 1);
        m.add_triangle(k, k2, k2 + 1);
    }
    p.add(m);
}
