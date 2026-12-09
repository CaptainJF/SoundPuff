//! Cover art and avatars: fetched only when a row is on screen, a few at a time, kept small.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use egui::{ColorImage, TextureHandle, TextureOptions};
use soundpuff_core::api::Api;

/// At most this many downloads at once (phones on mobile data).
const PARALLEL: usize = 6;

#[derive(Default)]
pub struct Art {
    tex: HashMap<String, TextureHandle>,
    /// The same, shrunk on the CPU for small rows: the GPU here has no mipmaps, so a big
    /// picture drawn small would come out grainy.
    tex_small: HashMap<String, TextureHandle>,
    /// A tiny blurred copy and its brightness, for the backdrop behind the pages.
    small: HashMap<String, (Arc<ColorImage>, f32)>,
    failed: HashSet<String>,
    /// When each picture was last asked for (a frame count), to let go of the oldest.
    used: HashMap<String, u64>,
    tick: u64,
    pending: HashSet<String>,
    waiting: Vec<String>,
}

pub enum ArtMsg {
    Done(String, Option<(ColorImage, ColorImage, ColorImage)>),
}

impl Art {
    /// The picture for `url` if it's here; otherwise it's asked for (once) and None.
    /// As `get`, the copy that suits being drawn `px` pixels across.
    pub fn get_sized(&mut self, url: &str, px: f32) -> Option<&TextureHandle> {
        if px <= SMALL as f32 * 1.1 && self.tex_small.contains_key(url) {
            // The small copy is enough (and may be all that's kept).
            self.used.insert(url.to_string(), self.tick);
            return self.tex_small.get(url);
        }
        self.get(url)
    }

    pub fn get(&mut self, url: &str) -> Option<&TextureHandle> {
        self.used.insert(url.to_string(), self.tick);
        if !self.tex.contains_key(url) && !self.failed.contains(url) && !self.pending.contains(url) && !self.waiting.iter().any(|w| w == url) {
            self.waiting.push(url.to_string());
        }
        self.tex.get(url)
    }

    /// Lets go of the pictures not drawn for longest once there are too many (GPU memory):
    /// a large copy is 1 MB, a small one 0.2 MB. One let go comes back from the disk cache.
    fn trim(&mut self) {
        const BIG: usize = 40;
        const SMALL_KEPT: usize = 250;
        let mut drop = |map: &mut HashMap<String, TextureHandle>, keep: usize, used: &HashMap<String, u64>| {
            if map.len() <= keep {
                return Vec::new();
            }
            let mut by_age: Vec<(u64, String)> = map.keys().map(|k| (used.get(k).copied().unwrap_or(0), k.clone())).collect();
            by_age.sort();
            let n = map.len() - keep;
            by_age.into_iter().take(n).map(|(_, k)| { map.remove(&k); k }).collect()
        };
        drop(&mut self.tex, BIG, &self.used);
        for k in drop(&mut self.tex_small, SMALL_KEPT, &self.used) {
            self.small.remove(&k);
        }
    }

    /// Starts what's waiting, newest first (what was just scrolled to).
    pub fn pump(&mut self, api: &Arc<Api>, tx: &Sender<super::Msg>, ctx: &egui::Context) {
        self.tick += 1;
        if self.tick % 60 == 0 {
            self.trim();
        }
        while self.pending.len() < PARALLEL {
            let Some(url) = self.waiting.pop() else { break };
            self.pending.insert(url.clone());
            let (api, tx, ctx) = (api.clone(), tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let img = fetch(&api, &url);
                let _ = tx.send(super::Msg::Art(ArtMsg::Done(url, img)));
                ctx.request_repaint();
            });
        }
        // What scrolled away before its turn isn't fetched.
        if self.waiting.len() > 40 {
            self.waiting.drain(..self.waiting.len() - 40);
        }
    }

    /// The backdrop's copy of `url`'s picture (once it's here) and how bright it is (0..1).
    pub fn small(&self, url: &str) -> Option<(Arc<ColorImage>, f32)> {
        self.small.get(url).cloned()
    }

    pub fn done(&mut self, ctx: &egui::Context, msg: ArtMsg) {
        let ArtMsg::Done(url, img) = msg;
        self.pending.remove(&url);
        match img {
            Some((img, small, thumb)) => {
                let ts = ctx.load_texture(format!("art-s:{url}"), thumb, TextureOptions::LINEAR);
                self.tex_small.insert(url.clone(), ts);
                let n = small.pixels.len().max(1) as f32;
                let luma = small.pixels.iter().map(|c| 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32).sum::<f32>() / n / 255.0;
                self.small.insert(url.clone(), (Arc::new(small), luma));
                let t = ctx.load_texture(format!("art:{url}"), img, TextureOptions::LINEAR);
                self.tex.insert(url, t);
            }
            None => {
                self.failed.insert(url);
            }
        }
    }
}

/// How large a picture is kept (px, its longer side): a profile's header picture spans the
/// screen and is kept sharp; covers and photos are small on screen.
pub fn max_side(url: &str) -> u32 {
    // Asked for at 500 (a list's or the player's big cover): kept at 500, not blown up from 300.
    if url.contains("/visuals-") { 2048 } else { 500 }
}

/// The picture at `url`, at most `max_side` px across (artwork URLs ask for 300 already).
/// The small copy's size (px): a row's cover, 72 pt on a 3x screen.
const SMALL: u32 = 220;

fn fetch(api: &Api, url: &str) -> Option<(ColorImage, ColorImage, ColorImage)> {
    let max = max_side(url);
    // SoundCloud's 300 px copies are compressed hard; the 500 px ones are clean.
    let url = url.replace("-large.", "-t500x500.").replace("-t300x300.", "-t500x500.");
    // Kept on disk: the next start draws it without the network (and its data).
    let file = art_dir().join(format!("{:016x}", {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        url.hash(&mut h);
        h.finish()
    }));
    let bytes = match std::fs::read(&file) {
        Ok(b) if !b.is_empty() => b,
        _ => {
            let b = api.http.get(&url).send().ok()?.error_for_status().ok()?.bytes().ok()?.to_vec();
            let _ = std::fs::create_dir_all(art_dir());
            let _ = std::fs::write(&file, &b);
            b
        }
    };
    let img = image::load_from_memory(&bytes).ok()?;
    // Shrunk with Lanczos (sharp, no grain), not the GPU's plain sampling.
    use image::imageops::FilterType;
    let img = if img.width().max(img.height()) > max { img.resize(max, max, FilterType::Lanczos3) } else { img };
    let thumb = if img.width().max(img.height()) > SMALL { img.resize(SMALL, SMALL, FilterType::Lanczos3) } else { img.clone() };
    let small = image::imageops::blur(&img.thumbnail(48, 48).to_rgba8(), 2.0);
    let rgba = img.to_rgba8();
    let to = |b: &image::RgbaImage| ColorImage::from_rgba_unmultiplied([b.width() as usize, b.height() as usize], b.as_raw());
    Some((to(&rgba), to(&small), to(&thumb.to_rgba8())))
}

fn art_dir() -> std::path::PathBuf {
    soundpuff_core::cache_root().join("art-cache")
}

/// Clears the picture cache once it holds over 1000 pictures (some 30 MB), so it can't grow
/// without end. Called at start.
pub fn trim_cache() {
    if std::fs::read_dir(art_dir()).map(|d| d.count()).unwrap_or(0) > 1000 {
        let _ = std::fs::remove_dir_all(art_dir());
    }
}
