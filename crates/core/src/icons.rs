//! Icons from Lucide (lucide.dev, ISC license: assets/icons/LICENSE-lucide.txt), drawn
//! from their SVGs: rasterised white once per size, then tinted when painted.

use egui::{Color32, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2};

pub const SHUFFLE: &str = include_str!("../../../assets/icons/shuffle.svg");
pub const REPEAT: &str = include_str!("../../../assets/icons/repeat.svg");
pub const REPEAT_ONE: &str = include_str!("../../../assets/icons/repeat-1.svg");
pub const VOLUME: &str = include_str!("../../../assets/icons/volume-2.svg");
pub const VOLUME_LOW: &str = include_str!("../../../assets/icons/volume-1.svg");
pub const VOLUME_OFF: &str = include_str!("../../../assets/icons/volume-x.svg");
pub const LYRICS: &str = include_str!("../../../assets/icons/mic-vocal.svg");
pub const QUEUE: &str = include_str!("../../../assets/icons/list-music.svg");
pub const MINI: &str = include_str!("../../../assets/icons/picture-in-picture-2.svg");
pub const OUTPUT: &str = include_str!("../../../assets/icons/monitor-speaker.svg");
pub const DOWN: &str = include_str!("../../../assets/icons/chevron-down.svg");
pub const BELL: &str = include_str!("../../../assets/icons/bell.svg");
pub const UP: &str = include_str!("../../../assets/icons/chevron-up.svg");
pub const HOME: &str = include_str!("../../../assets/icons/house.svg");
pub const SEARCH: &str = include_str!("../../../assets/icons/search.svg");
pub const LIBRARY: &str = include_str!("../../../assets/icons/library.svg");
pub const SETTINGS: &str = include_str!("../../../assets/icons/settings-2.svg");
pub const PREV: &str = include_str!("../../../assets/icons/skip-back.svg");
pub const NEXT: &str = include_str!("../../../assets/icons/skip-forward.svg");
pub const HEART: &str = include_str!("../../../assets/icons/heart.svg");
pub const HEART_FILL: &str = include_str!("../../../assets/icons/heart-fill.svg");
pub const BACK: &str = include_str!("../../../assets/icons/arrow-left.svg");
pub const HOME_FILL: &str = include_str!("../../../assets/icons/house-fill.svg");
pub const FEED: &str = include_str!("../../../assets/icons/feed.svg");
pub const COMMENT: &str = include_str!("../../../assets/icons/message-square.svg");
pub const ADD: &str = include_str!("../../../assets/icons/list-plus.svg");

/// Paints `svg` `size` points across, centred on `c`, in `col`.
pub fn paint(p: &egui::Painter, svg: &'static str, c: Pos2, size: f32, col: Color32) {
    let ctx = p.ctx();
    let px = (size * ctx.pixels_per_point()).round().max(4.0) as u32;
    let id = egui::Id::new(("lucide", svg.as_ptr() as usize, px));
    let tex = ctx.data(|d| d.get_temp::<TextureHandle>(id)).or_else(|| {
        let img = raster(svg, px)?;
        let t = ctx.load_texture(format!("icon-{}", id.value()), img, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        Some(t)
    });
    if let Some(t) = tex {
        let r = Rect::from_center_size(c, vec2(size, size));
        p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), col);
    }
}

fn raster(svg: &str, px: u32) -> Option<egui::ColorImage> {
    let svg = svg.replace("currentColor", "#ffffff");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let mut pix = resvg::tiny_skia::Pixmap::new(px, px)?;
    let s = px as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pix.as_mut());
    // tiny-skia is premultiplied, as egui's textures are.
    let rgba: Vec<Color32> = pix.pixels().iter().map(|q| Color32::from_rgba_premultiplied(q.red(), q.green(), q.blue(), q.alpha())).collect();
    Some(egui::ColorImage { size: [px as usize, px as usize], pixels: rgba, source_size: vec2(px as f32, px as f32) })
}
