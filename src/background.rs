//! App background, as in Tapehouse: your own image, GIF or video (or a Wallpaper Engine
//! wallpaper) behind everything instead of the song's blurred artwork, with how dark, how
//! blurred, how it fits and how solid the panels are. Settings are app-wide; files you add
//! are copied into the app's data folder. Videos play through ffmpeg, scaled down and paced
//! here; with motion switched off, nothing runs and a still frame stands in.

use crate::i18n::{tl, tlf};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, pos2, vec2};
use serde_json::{Value, json};

pub struct Item {
    pub id: String,
    pub name: String,
    /// File name in the backgrounds folder.
    pub file: String,
    pub gif: bool,
    pub video: bool,
    /// Imported from Wallpaper Engine.
    pub we: bool,
}

pub struct Settings {
    pub current: Option<String>,
    pub cover: bool,
    /// 0..0.85
    pub dim: f32,
    /// px, 0..24
    pub blur: f32,
    /// Panel opacity 0.2..0.95
    pub glass: f32,
    /// Stop a GIF / video while the window isn't in front.
    pub pause_away: bool,
    /// Videos and GIFs move (off: a still frame, nothing running).
    pub motion: bool,
    pub items: Vec<Item>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { current: None, cover: true, dim: 0.35, blur: 0.0, glass: 0.72, pause_away: true, motion: true, items: Vec::new() }
    }
}

/// A loaded background: its frames (one for a still image) and how long each shows.
struct Media {
    id: String,
    blur: f32,
    frames: Vec<(TextureHandle, f32)>,
    size: egui::Vec2,
    total: f32,
    motion: bool,
    /// A playing video: its ffmpeg, stopped when this goes.
    video: Option<Video>,
}

struct Video {
    child: Child,
    paused: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Drop for Video {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

enum Msg {
    Loaded(Media),
    Thumb(String, Option<TextureHandle>),
    Failed(String, String),
    Picked(Vec<PathBuf>),
    WeList(crate::wallpaper::WeList),
    WeThumb(String, Option<TextureHandle>),
    WeImported(Result<Item, String>),
}

pub struct Background {
    pub s: Settings,
    media: Option<Media>,
    loading: Option<(String, f32, bool)>,
    /// The Wallpaper Engine page: its list (None while scanning), thumbnails, an import running.
    we: Option<Option<crate::wallpaper::WeList>>,
    we_thumbs: std::collections::HashMap<String, Option<TextureHandle>>,
    we_busy: Option<String>,
    thumbs: std::collections::HashMap<String, Option<TextureHandle>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub open: bool,
    pub note: Option<String>,
    /// GIF clock, which stands still while paused.
    clock: f64,
    last: Option<f64>,
}

fn dir() -> PathBuf {
    crate::cache_root().join("backgrounds")
}
fn settings_path() -> PathBuf {
    crate::cache_root().join("background.json")
}

impl Background {
    pub fn load() -> Self {
        let (tx, rx) = unbounded();
        let mut s = Settings::default();
        if let Some(v) = std::fs::read(settings_path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            s.current = v["current"].as_str().map(String::from);
            s.cover = v["cover"].as_bool().unwrap_or(true);
            s.dim = v["dim"].as_f64().unwrap_or(0.35) as f32;
            s.blur = v["blur"].as_f64().unwrap_or(0.0) as f32;
            s.glass = v["glass"].as_f64().unwrap_or(0.72) as f32;
            s.pause_away = v["pause_away"].as_bool().unwrap_or(true);
            s.motion = v["motion"].as_bool().unwrap_or(true);
            for it in v["items"].as_array().into_iter().flatten() {
                let (Some(id), Some(name), Some(file)) = (it["id"].as_str(), it["name"].as_str(), it["file"].as_str()) else { continue };
                if dir().join(file).exists() {
                    s.items.push(Item { id: id.into(), name: name.into(), file: file.into(), gif: it["gif"].as_bool().unwrap_or(false), video: it["video"].as_bool().unwrap_or(false), we: it["we"].as_bool().unwrap_or(false) });
                }
            }
            if s.current.as_ref().is_some_and(|c| !s.items.iter().any(|i| &i.id == c)) {
                s.current = None;
            }
        }
        Self { s, media: None, loading: None, we: None, we_thumbs: Default::default(), we_busy: None, thumbs: Default::default(), tx, rx, open: false, note: None, clock: 0.0, last: None }
    }

    pub fn save(&self) {
        let s = &self.s;
        let items: Vec<Value> = s.items.iter().map(|i| json!({"id": i.id, "name": i.name, "file": i.file, "gif": i.gif, "video": i.video, "we": i.we})).collect();
        let v = json!({"current": s.current, "cover": s.cover, "dim": s.dim, "blur": s.blur, "glass": s.glass, "pause_away": s.pause_away, "motion": s.motion, "items": items});
        let _ = std::fs::create_dir_all(crate::cache_root());
        let _ = std::fs::write(settings_path(), v.to_string());
    }

    /// Whether a background of yours is chosen (the artwork glow steps aside).
    pub fn active(&self) -> bool {
        self.s.current.is_some()
    }

    /// Copies files in as backgrounds; the last one becomes the background.
    pub fn add_files(&mut self, files: &[PathBuf]) {
        let mut last = None;
        for f in files {
            let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let video = VIDEO_EXT.contains(&ext.as_str());
            if !IMAGE_EXT.contains(&ext.as_str()) && !video {
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.note = Some(tlf(tl("{} は背景に使えません（画像・GIF・動画のみ）"), &[&name]));
                continue;
            }
            let id = format!("f-{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
            let file = format!("{id}.{ext}");
            let _ = std::fs::create_dir_all(dir());
            if let Err(e) = std::fs::copy(f, dir().join(&file)) {
                self.note = Some(tlf(tl("コピーできませんでした: {}"), &[&e]));
                continue;
            }
            let name: String = f.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().chars().take(60).collect();
            self.s.items.push(Item { id: id.clone(), name: name.clone(), file, gif: ext == "gif", video, we: false });
            last = Some((id, name));
        }
        if let Some((id, name)) = last {
            self.s.current = Some(id);
            self.note = Some(tlf(tl("「{}」を背景にしました"), &[&name]));
            self.save();
        }
    }

    fn remove(&mut self, id: &str) {
        if let Some(k) = self.s.items.iter().position(|i| i.id == id) {
            let it = self.s.items.remove(k);
            // A Wallpaper Engine import is a folder of its own.
            match it.file.split_once('/') {
                Some((folder, _)) => drop(std::fs::remove_dir_all(dir().join(folder))),
                None => drop(std::fs::remove_file(dir().join(&it.file))),
            }
        }
        if self.s.current.as_deref() == Some(id) {
            self.s.current = None;
        }
        self.thumbs.remove(id);
        self.save();
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Loaded(m) => {
                    if self.loading.as_ref().is_some_and(|(id, b, mo)| *id == m.id && *b == m.blur && *mo == m.motion) {
                        self.loading = None;
                    }
                    if self.s.current.as_deref() == Some(&m.id) {
                        self.media = Some(m);
                    }
                }
                Msg::Thumb(id, t) => {
                    self.thumbs.insert(id, t);
                }
                Msg::Failed(id, e) => {
                    self.loading = None;
                    self.note = Some(tlf(tl("背景を読み込めませんでした: {}"), &[&e]));
                    if self.s.current.as_deref() == Some(&id) {
                        self.s.current = None;
                    }
                }
                Msg::Picked(files) => self.add_files(&files),
                Msg::WeList(l) => {
                    if self.we.is_some() {
                        self.we = Some(Some(l));
                    }
                }
                Msg::WeThumb(f, t) => {
                    self.we_thumbs.insert(f, t);
                }
                Msg::WeImported(r) => {
                    self.we_busy = None;
                    match r {
                        Ok(it) => {
                            self.note = Some(tlf(tl("「{}」を背景にしました"), &[&it.name]));
                            self.s.current = Some(it.id.clone());
                            self.s.items.push(it);
                            self.we = None;
                            self.save();
                        }
                        Err(e) => self.note = Some(tlf(tl("取り込めませんでした: {}"), &[&e])),
                    }
                }
            }
        }
        // Load (or re-blur) the chosen background when it changes.
        let Some(cur) = self.s.current.clone() else {
            self.media = None;
            return;
        };
        let motion = self.s.motion;
        let have = self.media.as_ref().is_some_and(|m| m.id == cur && m.blur == self.s.blur && m.motion == motion);
        let asked = self.loading.as_ref().is_some_and(|(id, b, mo)| *id == cur && *b == self.s.blur && *mo == motion);
        if have || asked {
            return;
        }
        let Some(it) = self.s.items.iter().find(|i| i.id == cur) else { return };
        self.loading = Some((cur.clone(), self.s.blur, motion));
        let (path, gif, video, blur, tx, ctx) = (dir().join(&it.file), it.gif, it.video, self.s.blur, self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let got = if video { load_video(&ctx, &path, blur, motion) } else { decode(&ctx, &path, gif && motion, blur).map(|(f, s)| (f, s, None)) };
            let msg = match got {
                Ok((frames, size, video)) => {
                    let total = frames.iter().map(|f| f.1).sum();
                    Msg::Loaded(Media { id: cur, blur, frames, size, total, motion, video })
                }
                Err(e) => Msg::Failed(cur, e.to_string()),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    /// Paints the background (if one is chosen) over the whole window. Returns false if
    /// there's none (or it's still loading), so the caller draws its own.
    pub fn paint(&mut self, ctx: &egui::Context, p: &egui::Painter, screen: Rect) -> bool {
        self.pump(ctx);
        let Some(m) = &self.media else {
            if self.s.current.is_some() {
                p.rect_filled(screen, 0, crate::bg());
                return true;
            }
            return false;
        };
        let now = ctx.input(|i| i.time);
        let (min, focused) = ctx.input(|i| (i.viewport().minimized.unwrap_or(false), i.viewport().focused.unwrap_or(true)));
        let paused = min || (self.s.pause_away && !focused);
        if let Some(v) = &m.video {
            v.paused.store(paused, Ordering::Relaxed);
        }
        if let Some(last) = self.last {
            if !paused {
                self.clock += now - last;
            }
        }
        self.last = Some(now);
        // Which frame of a GIF.
        let (tex, wait) = if m.frames.len() > 1 && m.total > 0.0 {
            let mut t = (self.clock as f32) % m.total;
            let mut pick = (&m.frames[0].0, m.frames[0].1);
            for (tex, d) in &m.frames {
                if t < *d {
                    pick = (tex, d - t);
                    break;
                }
                t -= d;
            }
            (pick.0, Some(pick.1))
        } else {
            (&m.frames[0].0, None)
        };
        p.rect_filled(screen, 0, Color32::BLACK);
        let scale = if self.s.cover { (screen.width() / m.size.x).max(screen.height() / m.size.y) } else { (screen.width() / m.size.x).min(screen.height() / m.size.y) };
        let r = Rect::from_center_size(screen.center(), m.size * scale);
        p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        p.rect_filled(screen, 0, crate::shade((self.s.dim * 255.0) as u8));
        // A bright background is darkened on top of that, just enough for light text to read.
        let shown = f32::from_bits(LUMA.load(Ordering::Relaxed)) * (1.0 - self.s.dim);
        const READABLE: f32 = 0.26;
        let want = if shown > READABLE { 1.0 - READABLE / shown } else { 0.0 };
        let extra = ctx.animate_value_with_time(egui::Id::unique("bg-auto-dim"), want, 0.6);
        if extra > 0.004 {
            p.rect_filled(screen, 0, Color32::from_black_alpha((extra * 255.0) as u8));
        }
        if let Some(w) = wait.filter(|_| !paused) {
            ctx.request_repaint_after(Duration::from_secs_f32(w.max(0.016)));
        }
        true
    }

    /// The fill for panels over the background (sidebar, player bar).
    pub fn panel_fill(&self) -> Color32 {
        crate::shade((self.s.glass * 200.0) as u8)
    }

    fn thumb(&mut self, ctx: &egui::Context, it: &Item) -> Option<TextureHandle> {
        if let Some(t) = self.thumbs.get(&it.id) {
            return t.clone();
        }
        self.thumbs.insert(it.id.clone(), None);
        let (id, path, tx, ctx) = (it.id.clone(), dir().join(&it.file), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let img = if VIDEO_EXT.iter().any(|e| path.extension().is_some_and(|x| x.eq_ignore_ascii_case(e))) { video_still(&path, 320).ok() } else { image::open(&path).ok() };
            let t = img.map(|img| {
                let img = img.thumbnail(240, 160).to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
                ctx.load_texture(format!("bg-thumb:{id}"), ci, egui::TextureOptions::LINEAR)
            });
            let _ = tx.send(Msg::Thumb(id, t));
            ctx.request_repaint();
        });
        None
    }

    /// The settings window: your backgrounds, add / remove, and the sliders.
    pub fn dialog(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        // Dev hook: SC_BGWE opens the Wallpaper Engine page.
        if std::env::var("SC_BGWE").is_ok() {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| self.open_we(ctx));
        }
        // Files dropped on the window while it's open become backgrounds.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.add_files(&dropped);
        }
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let screen = ctx.content_rect();
        let size = vec2((screen.width() - 120.0).clamp(560.0, 940.0), (screen.height() - 100.0).clamp(380.0, 600.0));
        let modal = egui::Modal::new(egui::Id::unique("bg-dialog"))
            .backdrop_color(Color32::from_black_alpha(150))
            .frame(egui::Frame::NONE.fill(sheet()).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(0)).stroke(Stroke::new(1.0, crate::ink(16))).shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: Color32::from_black_alpha(120) }));
        let resp = modal.show(ctx, |ui| {
            let (full, _) = ui.allocate_exact_size(size, Sense::hover());
            let p = ui.painter().clone();

            // Header: title, the two tabs, close.
            let head = Rect::from_min_size(full.min, vec2(size.x, 72.0));
            p.text(pos2(head.left() + 28.0, head.top() + 30.0), egui::Align2::LEFT_CENTER, tl("背景"), crate::bold(22.0), crate::text());
            p.text(pos2(head.left() + 28.0, head.top() + 53.0), egui::Align2::LEFT_CENTER, tl("アプリの後ろに、好きな画像・GIF・動画を表示します"), FontId::proportional(12.0), crate::faint());
            let close_c = pos2(head.right() - 34.0, head.top() + 36.0);
            let close = ui.interact(Rect::from_center_size(close_c, vec2(32.0, 32.0)), ui.scope_id().with("bg-close"), Sense::click());
            p.circle_filled(close_c, 16.0, crate::ink(if close.hovered() { 28 } else { 12 }));
            let s = 4.5;
            for d in [vec2(s, s), vec2(s, -s)] {
                p.line_segment([close_c - d, close_c + d], Stroke::new(1.6, if close.hovered() { crate::text() } else { crate::dim() }));
            }
            if close.clicked() {
                self.open = false;
            }
            let tabs = Rect::from_min_size(pos2(close_c.x - 34.0 - 300.0, head.top() + 20.0), vec2(300.0, 34.0));
            let mut tab = self.we.is_some() as usize;
            if segmented(ui, tabs, &[tl("マイ背景"), "Wallpaper Engine"], &mut tab, "bg-tabs") {
                if tab == 1 { self.open_we(ctx) } else { self.we = None }
            }
            p.line_segment([pos2(full.left(), head.bottom()), pos2(full.right(), head.bottom())], Stroke::new(1.0, crate::ink(12)));

            // Footer: what just happened, and Done.
            let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - 60.0), full.max);
            p.line_segment([pos2(full.left(), foot.top()), pos2(full.right(), foot.top())], Stroke::new(1.0, crate::ink(12)));
            let msg = self.note.clone().unwrap_or_else(|| if self.we.is_some() { tl("選ぶとコピーされ、ワークショップの購読をやめても使えます").into() } else { tl("ファイルをこの画面にドロップしても追加できます").into() });
            crate::emoji::text(&p, pos2(foot.left() + 28.0, foot.center().y), egui::Align2::LEFT_CENTER, crate::elide(&msg, foot.width() - 200.0, 12.5), FontId::proportional(12.5), if self.note.is_some() { crate::text() } else { crate::faint() });
            if self.note.is_some() {
                p.circle_filled(pos2(foot.left() + 18.0, foot.center().y), 3.0, crate::ORANGE);
            }
            let done = Rect::from_min_size(pos2(foot.right() - 28.0 - 92.0, foot.center().y - 17.0), vec2(92.0, 34.0));
            let d = ui.interact(done, ui.scope_id().with("bg-done"), Sense::click());
            p.rect_filled(done, CornerRadius::same(17), if d.hovered() { Color32::from_gray(225) } else { Color32::WHITE });
            p.text(done.center(), egui::Align2::CENTER_CENTER, tl("完了"), crate::bold(13.5), crate::bg());
            if d.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if d.clicked() {
                self.open = false;
            }

            let body = Rect::from_min_max(pos2(full.left(), head.bottom()), pos2(full.right(), foot.top()));
            if self.we.is_some() {
                let area = body.shrink2(vec2(28.0, 18.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                self.we_page(&mut child, area);
                return;
            }

            // Left: the tiles. Right: the settings.
            let side_w = 290.0;
            let side = Rect::from_min_max(pos2(body.right() - side_w, body.top()), body.max);
            let left = Rect::from_min_max(body.min, pos2(side.left(), body.bottom())).shrink2(vec2(28.0, 0.0));
            p.rect_filled(side, CornerRadius::ZERO, crate::ink(5));
            p.line_segment([pos2(side.left(), side.top()), pos2(side.left(), side.bottom())], Stroke::new(1.0, crate::ink(12)));

            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(left));
            self.my_tiles(&mut child, left, hovering_files);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(vec2(24.0, 20.0))));
            self.settings_panel(&mut child);
        });
        if resp.should_close() {
            self.open = false;
        }
    }

    /// The grid of your backgrounds: Add, None, then yours.
    fn my_tiles(&mut self, ui: &mut egui::Ui, area: Rect, hovering_files: bool) {
        let cols = if area.width() > 520.0 { 3 } else { 2 };
        let gap = 14.0;
        let tw = (area.width() - gap * (cols - 1) as f32 - 10.0) / cols as f32;
        let th = tw * 0.6;
        let mut pick: Option<Option<String>> = None;
        let mut del: Option<String> = None;
        let mut add = false;
        // None stands for "no tile" = the Add tile; Some(None) = No background.
        let mut cells: Vec<Option<Option<String>>> = vec![None, Some(None)];
        cells.extend(self.s.items.iter().map(|i| Some(Some(i.id.clone()))));
        egui::ScrollArea::vertical().max_height(area.height()).auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(18.0);
            for row in cells.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for cell in row {
                        let (r, resp) = ui.allocate_exact_size(vec2(tw, th + 30.0), Sense::click());
                        let img = Rect::from_min_size(r.min, vec2(tw, th));
                        let hov = resp.hovered();
                        if hov {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        match cell {
                            None => {
                                // Add: a dashed drop zone.
                                let lit = hov || hovering_files;
                                let p = ui.painter();
                                p.rect_filled(img, CornerRadius::same(12), if lit { Color32::from_rgba_unmultiplied(255, 85, 0, 22) } else { crate::ink(6) });
                                dashed_rect(p, img.shrink(1.0), 12.0, Stroke::new(1.4, if lit { crate::ORANGE } else { crate::ink(60) }));
                                let c = img.center() - vec2(0.0, 10.0);
                                p.circle_filled(c, 17.0, if lit { crate::ORANGE } else { crate::ink(22) });
                                p.line_segment([c - vec2(6.0, 0.0), c + vec2(6.0, 0.0)], Stroke::new(2.0, crate::text()));
                                p.line_segment([c - vec2(0.0, 6.0), c + vec2(0.0, 6.0)], Stroke::new(2.0, crate::text()));
                                p.text(c + vec2(0.0, 30.0), egui::Align2::CENTER_CENTER, if hovering_files { tl("ここにドロップ") } else { tl("画像・GIF・動画") }, FontId::proportional(11.5), crate::dim());
                                p.text(pos2(r.left() + 2.0, img.bottom() + 15.0), egui::Align2::LEFT_CENTER, tl("追加"), crate::bold(13.0), crate::text());
                                if resp.clicked() {
                                    add = true;
                                }
                            }
                            Some(id) => {
                                let on = self.s.current == *id;
                                let (name, tag, tex) = match id {
                                    None => (tl("背景なし（曲のジャケット）").to_string(), None, None),
                                    Some(id) => {
                                        let it = self.s.items.iter().find(|i| &i.id == id).map(|i| Item { id: i.id.clone(), name: i.name.clone(), file: i.file.clone(), gif: i.gif, video: i.video, we: i.we });
                                        match it {
                                            Some(it) => (it.name.clone(), it.tag(), self.thumb(ui.ctx(), &it)),
                                            None => continue,
                                        }
                                    }
                                };
                                let p = ui.painter();
                                p.rect_filled(img, CornerRadius::same(12), crate::ink(12));
                                if id.is_none() {
                                    // No background: the artwork glow, hinted by a soft orange blob.
                                    p.circle_filled(img.center() + vec2(-tw * 0.12, 4.0), th * 0.36, Color32::from_rgba_unmultiplied(255, 85, 0, 40));
                                    p.circle_filled(img.center() + vec2(tw * 0.14, -6.0), th * 0.28, Color32::from_rgba_unmultiplied(150, 80, 255, 36));
                                    p.text(img.center(), egui::Align2::CENTER_CENTER, tl("なし"), crate::bold(15.0), crate::dim());
                                }
                                if let Some(t) = &tex {
                                    cover_image(p, t, img, 12);
                                }
                                tile_chrome(p, img, tag, on, hov);
                                crate::emoji::text(p, pos2(r.left() + 2.0, img.bottom() + 15.0), egui::Align2::LEFT_CENTER, crate::elide(&name, tw - 10.0, 13.0), if on { crate::bold(13.0) } else { FontId::proportional(13.0) }, if on { crate::text() } else { crate::dim() });
                                let mut over_del = false;
                                if let Some(id) = id {
                                    let c = pos2(img.right() - 17.0, img.top() + 17.0);
                                    let d = ui.interact(Rect::from_center_size(c, vec2(26.0, 26.0)), ui.scope_id().with(("bg-del", id)), Sense::click());
                                    if hov || d.hovered() {
                                        let p = ui.painter();
                                        p.circle_filled(c, 12.0, if d.hovered() { Color32::from_rgb(220, 60, 50) } else { Color32::from_black_alpha(170) });
                                        let s = 3.6;
                                        for dv in [vec2(s, s), vec2(s, -s)] {
                                            p.line_segment([c - dv, c + dv], Stroke::new(1.5, crate::text()));
                                        }
                                    }
                                    over_del = d.hovered();
                                    if d.clicked() {
                                        del = Some(id.clone());
                                    }
                                }
                                if resp.clicked() && !over_del {
                                    pick = Some(id.clone());
                                }
                            }
                        }
                    }
                });
                ui.add_space(12.0);
            }
        });
        if add {
            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let exts: Vec<&str> = IMAGE_EXT.iter().chain(VIDEO_EXT).copied().collect();
                if let Some(files) = rfd::FileDialog::new().add_filter(tl("画像・GIF・動画"), &exts).pick_files() {
                    let _ = tx.send(Msg::Picked(files));
                    ctx.request_repaint();
                }
            });
        }
        if let Some(id) = del {
            self.remove(&id);
        } else if let Some(id) = pick {
            self.s.current = id;
            self.note = None;
            self.save();
        }
    }

    /// The right column: how it looks, and how it moves.
    fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let cur = self.s.current.as_ref().and_then(|c| self.s.items.iter().find(|i| &i.id == c));
        let moving = cur.is_some_and(|i| i.gif || i.video);
        let any = cur.is_some();
        let mut changed = false;
        section(ui, tl("見た目"));
        ui.add_enabled_ui(any, |ui| {
            changed |= slider(ui, tl("暗くする"), &mut self.s.dim, 0.0..=0.85, |v| format!("{}%", (v * 100.0).round()));
            changed |= slider(ui, tl("ぼかし"), &mut self.s.blur, 0.0..=24.0, |v| format!("{}px", v.round()));
            changed |= slider(ui, tl("パネルの濃さ"), &mut self.s.glass, 0.2..=0.95, |v| format!("{}%", (v * 100.0).round()));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tl("表示")).size(13.0).color(crate::text()));
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
            let mut k = (!self.s.cover) as usize;
            if segmented(ui, r, &[tl("画面いっぱい"), tl("全体を表示")], &mut k, "bg-fit") {
                self.s.cover = k == 0;
                changed = true;
            }
        });
        ui.add_space(20.0);
        section(ui, tl("動き"));
        changed |= toggle(ui, tl("動く背景"), if self.s.motion { tl("動画・GIF を再生します") } else { tl("静止画で表示（軽量）") }, &mut self.s.motion, true);
        ui.add_space(6.0);
        changed |= toggle(ui, tl("裏にある間は停止"), tl("ウィンドウが前面にない間は止めます"), &mut self.s.pause_away, self.s.motion);
        if !any {
            ui.add_space(14.0);
            ui.label(egui::RichText::new(tl("背景を選ぶと、見た目を調整できます")).size(12.0).color(crate::faint()));
        } else if !moving {
            ui.add_space(14.0);
            ui.label(egui::RichText::new(tl("「動き」は動画・GIF の背景で効きます")).size(12.0).color(crate::faint()));
        }
        // Saved once a slider is let go, not on every step of a drag.
        if changed && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.save();
        }
        if ui.ctx().input(|i| i.pointer.any_released()) {
            self.save();
        }
    }
}

/// Decodes an image (every frame of a GIF), sized for the window and blurred if asked.
/// Blur runs on a smaller copy: the GPU scales it back up, and that's smooth anyway.
/// How bright the background shown is (0..1, mean luma of a sample of its pixels), set as
/// it's decoded and, for a video, as it plays: bright ones get darkened enough to keep the
/// app's light text readable over them.
static LUMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn mean_luma(rgba: &[u8]) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0u32);
    for px in rgba.chunks_exact(4).step_by(97) {
        sum += (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0;
        n += 1;
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

fn set_luma(v: f32) {
    LUMA.store(v.to_bits(), Ordering::Relaxed);
}

fn decode(ctx: &egui::Context, path: &Path, gif: bool, blur: f32) -> anyhow::Result<(Vec<(TextureHandle, f32)>, egui::Vec2)> {
    use image::AnimationDecoder;
    let max_w: u32 = if blur > 0.0 { 640 } else if gif { 1280 } else { 2560 };
    let sigma = blur * max_w as f32 / 1920.0;
    let prep = |img: image::DynamicImage| -> image::RgbaImage {
        let img = if img.width() > max_w { img.resize(max_w, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
        let img = img.to_rgba8();
        if sigma > 0.0 { image::imageops::fast_blur(&img, sigma) } else { img }
    };
    let tex = |img: &image::RgbaImage, k: usize| {
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img);
        ctx.load_texture(format!("bg:{}:{k}", path.display()), ci, egui::TextureOptions::LINEAR)
    };
    if gif {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        let frames = image::codecs::gif::GifDecoder::new(file)?.into_frames();
        let mut out = Vec::new();
        let mut size = egui::Vec2::ZERO;
        // At most ~300 frames: enough for any loop, and a cap on memory.
        for (k, f) in frames.take(300).enumerate() {
            let f = f?;
            let (n, d) = f.delay().numer_denom_ms();
            let secs = if d == 0 { 0.1 } else { (n as f32 / d as f32 / 1000.0).max(0.02) };
            let img = prep(image::DynamicImage::ImageRgba8(f.into_buffer()));
            size = vec2(img.width() as f32, img.height() as f32);
            if k == 0 {
                set_luma(mean_luma(img.as_raw()));
            }
            out.push((tex(&img, k), secs));
        }
        anyhow::ensure!(!out.is_empty(), "{}", tl("フレームがありません").to_string());
        return Ok((out, size));
    }
    let img = prep(image::open(path)?);
    set_luma(mean_luma(img.as_raw()));
    let size = vec2(img.width() as f32, img.height() as f32);
    Ok((vec![(tex(&img, 0), 0.0)], size))
}

/// Sidebar entry icon: a little picture frame with a mountain.
pub fn icon(p: &egui::Painter, c: Pos2, col: Color32) {
    let r = Rect::from_center_size(c, vec2(16.0, 13.0));
    p.rect_stroke(r, CornerRadius::same(2), Stroke::new(1.5, col), egui::StrokeKind::Middle);
    p.line(vec![r.left_bottom() + vec2(2.0, -2.5), c + vec2(-1.5, 0.0), c + vec2(1.5, 2.5), c + vec2(3.5, 0.5), r.right_bottom() + vec2(-2.0, -2.5)], Stroke::new(1.3, col));
    p.circle_filled(c + vec2(3.5, -2.5), 1.4, col);
}

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const VIDEO_EXT: &[&str] = &["mp4", "webm", "mov", "m4v", "mkv"];

impl Item {
    /// The badge on its tile.
    fn tag(&self) -> Option<&'static str> {
        match (self.we, self.video, self.gif) {
            (true, true, _) => Some(tl("WE · 動画")),
            (true, false, _) => Some("WE · Web"),
            (_, true, _) => Some(tl("動画")),
            (_, _, true) => Some("GIF"),
            _ => None,
        }
    }
}

impl Background {
    fn open_we(&mut self, ctx: &egui::Context) {
        self.we = Some(None);
        self.note = None;
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::WeList(crate::wallpaper::scan()));
            ctx.request_repaint();
        });
    }

    fn we_thumb(&mut self, ctx: &egui::Context, pv: &Path) -> Option<TextureHandle> {
        let key = pv.to_string_lossy().into_owned();
        if let Some(t) = self.we_thumbs.get(&key) {
            return t.clone();
        }
        self.we_thumbs.insert(key.clone(), None);
        let (pv, tx, ctx) = (pv.to_path_buf(), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let t = image::open(&pv).ok().map(|img| {
                let img = img.thumbnail(240, 160).to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
                ctx.load_texture(format!("we-thumb:{key}"), ci, egui::TextureOptions::LINEAR)
            });
            let _ = tx.send(Msg::WeThumb(key, t));
            ctx.request_repaint();
        });
        None
    }

    /// The Wallpaper Engine tab: the library's video and web wallpapers.
    fn we_page(&mut self, ui: &mut egui::Ui, area: Rect) {
        let Some(Some(list)) = &self.we else {
            let p = ui.painter();
            crate::spinner(p, area.center() - vec2(0.0, 14.0), ui.input(|i| i.time) as f32);
            p.text(area.center() + vec2(0.0, 16.0), egui::Align2::CENTER_CENTER, tl("ライブラリを探しています…"), FontId::proportional(13.0), crate::dim());
            ui.ctx().request_repaint();
            return;
        };
        if !list.found {
            ui.painter().text(area.center(), egui::Align2::CENTER_CENTER, "この PC に Wallpaper Engine が見つかりません（Steam でインストールが必要です）", FontId::proportional(13.0), crate::dim());
            return;
        }
        let mut info = tlf(tl("動画・Web 壁紙 {} 件"), &[&list.items.len()]);
        if list.scenes > 0 {
            info += &tlf(tl("　·　シーン壁紙 {} 件は Wallpaper Engine 専用のため対象外"), &[&list.scenes]);
        }
        ui.label(egui::RichText::new(info).size(12.5).color(crate::dim()));
        ui.label(egui::RichText::new(tl("Web 壁紙は、プレビュー画像（GIF なら動きます）で表示します")).size(12.0).color(crate::faint()));
        ui.add_space(12.0);
        let items = list.items.clone();
        let have: std::collections::HashSet<String> = self.s.items.iter().filter(|i| i.we).map(|i| i.name.clone()).collect();
        let cols = ((area.width() + 14.0) / 200.0).floor().max(2.0) as usize;
        let gap = 14.0;
        let tw = (area.width() - gap * (cols - 1) as f32 - 10.0) / cols as f32;
        let th = tw * 0.58;
        let mut chosen = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for row in items.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for it in row {
                        let (r, resp) = ui.allocate_exact_size(vec2(tw, th + 30.0), Sense::click());
                        let img = Rect::from_min_size(r.min, vec2(tw, th));
                        let hov = resp.hovered();
                        let tex = it.preview.as_ref().and_then(|pv| self.we_thumb(ui.ctx(), pv));
                        let p = ui.painter();
                        p.rect_filled(img, CornerRadius::same(12), crate::ink(12));
                        if let Some(t) = &tex {
                            cover_image(p, t, img, 12);
                        }
                        let added = have.contains(&it.name);
                        tile_chrome(p, img, Some(if it.kind == "video" { tl("動画") } else { "Web" }), false, hov);
                        if added {
                            let b = Rect::from_min_size(pos2(img.right() - 70.0, img.top() + 9.0), vec2(61.0, 19.0));
                            p.rect_filled(b, CornerRadius::same(10), crate::ORANGE);
                            p.text(b.center(), egui::Align2::CENTER_CENTER, tl("追加済み"), crate::bold(10.5), Color32::WHITE);
                        }
                        if self.we_busy.as_deref() == Some(&it.name) {
                            p.rect_filled(img, CornerRadius::same(12), Color32::from_black_alpha(160));
                            crate::spinner(p, img.center() - vec2(0.0, 8.0), ui.input(|i| i.time) as f32);
                            p.text(img.center() + vec2(0.0, 18.0), egui::Align2::CENTER_CENTER, tl("コピー中…"), FontId::proportional(12.0), crate::text());
                            ui.ctx().request_repaint();
                        }
                        crate::emoji::text(p, pos2(r.left() + 2.0, img.bottom() + 15.0), egui::Align2::LEFT_CENTER, crate::elide(&it.name, tw - 10.0, 13.0), FontId::proportional(13.0), if hov { crate::text() } else { crate::dim() });
                        if hov {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() && self.we_busy.is_none() {
                            chosen = Some(it.clone());
                        }
                    }
                });
                ui.add_space(12.0);
            }
        });
        // Dev hook: SC_BGWE_PICK=n imports the n-th one.
        if let Some(n) = std::env::var("SC_BGWE_PICK").ok().and_then(|v| v.parse::<usize>().ok()) {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| chosen = items.get(n).cloned());
        }
        if let Some(it) = chosen {
            self.we_busy = Some(it.name.clone());
            let (tx, ctx) = (self.tx.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::WeImported(crate::wallpaper::import(&dir(), &it)));
                ctx.request_repaint();
            });
        }
    }
}

// ---- the dialog's own controls ----

fn sheet() -> Color32 {
    if crate::light() { Color32::from_rgb(252, 251, 253) } else { Color32::from_rgb(24, 21, 28) }
}

/// A section heading in the settings column.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).font(crate::bold(11.5)).color(crate::faint()));
    ui.add_space(10.0);
}

/// Pill-shaped tabs / choices in `r`; true when the choice changed.
pub(crate) fn segmented(ui: &mut egui::Ui, r: Rect, labels: &[&str], sel: &mut usize, salt: &str) -> bool {
    let p = ui.painter();
    let enabled = ui.is_enabled();
    p.rect_filled(r, CornerRadius::same((r.height() / 2.0) as u8), crate::ink(14));
    let w = r.width() / labels.len() as f32;
    // The white thumb slides to the chosen one.
    let x = ui.ctx().animate_value_with_time(ui.scope_id().with((salt, "thumb")), r.left() + w * *sel as f32, 0.18);
    let thumb = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())).shrink(3.0);
    p.rect_filled(thumb, CornerRadius::same((thumb.height() / 2.0) as u8), crate::ink(if enabled { 235 } else { 90 }));
    let mut changed = false;
    for (k, l) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(r.left() + w * k as f32, r.top()), vec2(w, r.height()));
        let resp = ui.interact(cell, ui.scope_id().with((salt, k)), Sense::click());
        let on = *sel == k;
        let col = if on { crate::bg() } else if resp.hovered() { crate::text() } else { crate::dim() };
        // Smaller type where a label wouldn't fit its part (four parts, a long word).
        let font = |size: f32| if on { crate::bold(size) } else { FontId::proportional(size) };
        let room = w - 14.0;
        let full = ui.painter().layout_no_wrap(l.to_string(), font(12.5), col).size().x;
        let size = if full > room { (12.5 * room / full).max(9.0) } else { 12.5 };
        ui.painter().text(cell.center(), egui::Align2::CENTER_CENTER, *l, font(size), col);
        if resp.hovered() && enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !on {
            *sel = k;
            changed = true;
        }
    }
    changed
}

/// A labelled slider: name and value above a thin orange track with a white knob.
fn slider(ui: &mut egui::Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, fmt: impl Fn(f32) -> String) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let enabled = ui.is_enabled();
    let track = Rect::from_min_max(pos2(r.left() + 8.0, r.top() + 31.0), pos2(r.right() - 8.0, r.top() + 35.0));
    let hit = ui.interact(track.expand2(vec2(8.0, 10.0)), ui.scope_id().with(("slider", label)), Sense::click_and_drag());
    let (lo, hi) = (*range.start(), *range.end());
    let mut changed = false;
    if let Some(pos) = hit.interact_pointer_pos().filter(|_| hit.dragged() || hit.clicked() || hit.is_pointer_button_down_on()) {
        let t = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let nv = lo + (hi - lo) * t;
        let nv = if hi - lo > 2.0 { nv.round() } else { (nv * 100.0).round() / 100.0 };
        if nv != *v {
            *v = nv;
            changed = true;
        }
    }
    let t = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let p = ui.painter();
    p.text(pos2(r.left(), r.top() + 9.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), if enabled { crate::text() } else { crate::faint() });
    p.text(pos2(r.right(), r.top() + 9.0), egui::Align2::RIGHT_CENTER, fmt(*v), FontId::proportional(12.5), if hit.dragged() { crate::ORANGE } else { crate::dim() });
    p.rect_filled(track, CornerRadius::same(2), crate::ink(28));
    let filled = Rect::from_min_max(track.min, pos2(track.left() + track.width() * t, track.bottom()));
    p.rect_filled(filled, CornerRadius::same(2), if enabled { crate::ORANGE } else { crate::ink(60) });
    let knob = pos2(filled.right(), track.center().y);
    let big = hit.hovered() || hit.dragged();
    if enabled {
        p.circle_filled(knob, if big { 8.5 } else { 7.0 }, Color32::WHITE);
        if hit.dragged() {
            p.circle_filled(knob, 14.0, Color32::from_rgba_unmultiplied(255, 85, 0, 40));
        }
        if big {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    changed
}

/// A row with a name, a line of explanation, and an on/off switch on the right.
pub fn toggle(ui: &mut egui::Ui, label: &str, desc: &str, v: &mut bool, enabled: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let resp = if enabled { resp } else { resp.on_hover_text(tl("「動く背景」がオンのときに使えます")) };
    let p = ui.painter();
    p.text(pos2(r.left(), r.top() + 12.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), if enabled { crate::text() } else { crate::faint() });
    p.text(pos2(r.left(), r.top() + 31.0), egui::Align2::LEFT_CENTER, desc, FontId::proportional(11.5), crate::faint());
    let sw = Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), vec2(38.0, 22.0));
    let t = ui.ctx().animate_bool_with_time(ui.scope_id().with(("toggle", label)), *v, 0.15);
    let on_col = if enabled { crate::ORANGE } else { Color32::from_rgba_unmultiplied(255, 85, 0, 70) };
    let off_col = crate::ink(if enabled { 40 } else { 18 });
    p.rect_filled(sw, CornerRadius::same(11), lerp_color(off_col, on_col, t));
    let k = pos2(egui::lerp(sw.left() + 11.0..=sw.right() - 11.0, t), sw.center().y);
    p.circle_filled(k, 8.0, crate::ink(if enabled { 255 } else { 120 }));
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if enabled && resp.clicked() {
        *v = !*v;
        return true;
    }
    false
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// A rounded dashed outline (the Add tile).
fn dashed_rect(p: &egui::Painter, r: Rect, radius: f32, stroke: Stroke) {
    let mut pts = Vec::new();
    let corner = |c: Pos2, a0: f32, pts: &mut Vec<Pos2>| {
        for k in 0..=6 {
            let a = a0 + std::f32::consts::FRAC_PI_2 * k as f32 / 6.0;
            pts.push(c + vec2(a.cos(), a.sin()) * radius);
        }
    };
    use std::f32::consts::PI;
    corner(pos2(r.right() - radius, r.top() + radius), -PI / 2.0, &mut pts);
    corner(pos2(r.right() - radius, r.bottom() - radius), 0.0, &mut pts);
    corner(pos2(r.left() + radius, r.bottom() - radius), PI / 2.0, &mut pts);
    corner(pos2(r.left() + radius, r.top() + radius), PI, &mut pts);
    pts.push(pts[0]);
    p.extend(egui::Shape::dashed_line(&pts, stroke, 6.0, 5.0));
}

/// An image cropped to fill `r`, with rounded corners.
fn cover_image(p: &egui::Painter, t: &TextureHandle, r: Rect, radius: u8) {
    let sz = t.size_vec2();
    let k = (r.width() / sz.x).max(r.height() / sz.y);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2((r.width() / (sz.x * k)).min(1.0), (r.height() / (sz.y * k)).min(1.0)));
    let mut mesh = egui::Mesh::with_texture(t.id());
    // Rounded: a fan over the rounded outline, each point's uv from its place in the rect.
    let mut ring = Vec::new();
    let rad = radius as f32;
    use std::f32::consts::PI;
    for (c, a0) in [(pos2(r.right() - rad, r.top() + rad), -PI / 2.0), (pos2(r.right() - rad, r.bottom() - rad), 0.0), (pos2(r.left() + rad, r.bottom() - rad), PI / 2.0), (pos2(r.left() + rad, r.top() + rad), PI)] {
        for k in 0..=5 {
            let a = a0 + PI / 2.0 * k as f32 / 5.0;
            ring.push(c + vec2(a.cos(), a.sin()) * rad);
        }
    }
    let uv_of = |q: Pos2| pos2(uv.left() + (q.x - r.left()) / r.width() * uv.width(), uv.top() + (q.y - r.top()) / r.height() * uv.height());
    let c = r.center();
    mesh.vertices.push(egui::epaint::Vertex { pos: c, uv: uv_of(c), color: Color32::WHITE });
    for q in &ring {
        mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv_of(*q), color: Color32::WHITE });
    }
    let n = ring.len() as u32;
    for k in 0..n {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    p.add(mesh);
}

/// A tile's badge (top left), and its ring when chosen or hovered.
fn tile_chrome(p: &egui::Painter, img: Rect, tag: Option<&str>, on: bool, hov: bool) {
    if let Some(tag) = tag {
        let w = p.layout_no_wrap(tag.to_string(), crate::bold(10.0), crate::text()).size().x;
        let b = Rect::from_min_size(img.min + vec2(9.0, 9.0), vec2(w + 14.0, 19.0));
        p.rect_filled(b, CornerRadius::same(10), Color32::from_black_alpha(165));
        p.text(b.center(), egui::Align2::CENTER_CENTER, tag, crate::bold(10.0), crate::text());
    }
    if on {
        p.rect_stroke(img.expand(3.0), CornerRadius::same(15), Stroke::new(2.5, crate::ORANGE), egui::StrokeKind::Inside);
        // A check in the corner.
        let c = pos2(img.left() + 18.0, img.bottom() - 18.0);
        p.circle_filled(c, 11.0, crate::ORANGE);
        p.line(vec![c + vec2(-4.5, 0.0), c + vec2(-1.2, 3.4), c + vec2(4.8, -3.2)], Stroke::new(2.0, Color32::WHITE));
    } else if hov {
        p.rect_stroke(img, CornerRadius::same(12), Stroke::new(1.5, crate::ink(110)), egui::StrokeKind::Inside);
    }
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// ffmpeg / ffprobe: on PATH, or next to each other in a folder the app knows.
fn tool(name: &str) -> PathBuf {
    let ok = |p: &Path| hidden(Command::new(p).arg("-version").stdout(Stdio::null()).stderr(Stdio::null())).status().is_ok_and(|s| s.success());
    let plain = PathBuf::from(name);
    if ok(&plain) {
        return plain;
    }
    let bundled = crate::cache_root().join("ffmpeg").join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if bundled.exists() { bundled } else { plain }
}

fn ffmpeg_missing(e: std::io::Error) -> anyhow::Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        anyhow::anyhow!("{}", tl("動画の再生には ffmpeg が必要です（見つかりません）").to_string())
    } else {
        e.into()
    }
}

/// One frame of a video (a second in, or the first if it's shorter), `w` wide.
fn video_still(path: &Path, w: u32) -> anyhow::Result<image::DynamicImage> {
    for at in ["1", "0"] {
        let out = hidden(Command::new(tool("ffmpeg")).args(["-hide_banner", "-loglevel", "error", "-ss", at, "-i"]).arg(path).args(["-frames:v", "1", "-vf", &format!("scale={w}:-2"), "-f", "image2pipe", "-vcodec", "png", "-"]).stdin(Stdio::null()).stderr(Stdio::null()))
            .output()
            .map_err(ffmpeg_missing)?;
        if let Ok(img) = image::load_from_memory(&out.stdout) {
            return Ok(img);
        }
    }
    anyhow::bail!("{}", tl("動画を読めませんでした").to_string())
}

/// A video background: with motion, ffmpeg decodes it scaled down (and blurred) to raw
/// frames that a thread paces at 30 fps into one texture; it simply stops reading while
/// paused, and ffmpeg waits on the pipe. Without motion, one still frame.
/// A light copy of a big video (at most 1280 wide, 30 fps, no sound), made once beside it.
/// Decoding a 4K/60 wallpaper costs hundreds of MB and a lot of CPU every second; the copy
/// costs a fraction, and the background never shows more than 1280 wide anyway.
fn light_copy(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{stem}.light.mp4"))
}

fn make_light_copy(path: &Path) {
    static BUSY: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    {
        let mut busy = BUSY.lock().unwrap();
        if busy.iter().any(|p| p == path) {
            return;
        }
        busy.push(path.to_path_buf());
    }
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let out = light_copy(&path);
        let part = out.with_extension("part.mp4");
        let ok = hidden(Command::new(tool("ffmpeg")).args(["-hide_banner", "-loglevel", "error", "-y", "-hwaccel", "auto", "-i"]).arg(&path)
            .args(["-an", "-vf", "fps=30,scale='min(1280,iw)':-2", "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p", "-threads", "2"])
            .arg(&part).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()))
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            let _ = std::fs::rename(&part, &out);
        } else {
            let _ = std::fs::remove_file(&part);
        }
        BUSY.lock().unwrap().retain(|p| p != &path);
    });
}

fn load_video(ctx: &egui::Context, path: &Path, blur: f32, motion: bool) -> anyhow::Result<(Vec<(TextureHandle, f32)>, egui::Vec2, Option<Video>)> {
    let light = light_copy(path);
    let path: &Path = if light.exists() { &light } else { path };
    let probe = hidden(Command::new(tool("ffprobe")).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x"]).arg(path).stdin(Stdio::null()))
        .output()
        .map_err(ffmpeg_missing)?;
    let dims = String::from_utf8_lossy(&probe.stdout);
    let (sw, sh) = dims.trim().lines().next().and_then(|l| l.split_once('x')).and_then(|(a, b)| Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?))).ok_or_else(|| anyhow::anyhow!("{}", tl("動画の大きさを読めませんでした").to_string()))?;
    if motion && (sw > 1280 || sh > 1280) && !path.ends_with(light.file_name().unwrap_or_default()) {
        make_light_copy(path);
    }
    let w = if blur > 0.0 { 480 } else { sw.min(1280) } / 2 * 2;
    let h = ((w as f32 * sh as f32 / sw as f32 / 2.0).round() as u32 * 2).max(2);
    let sigma = blur * w as f32 / 1920.0;
    let size = vec2(w as f32, h as f32);
    let name = format!("bg-video:{}", path.display());
    if !motion {
        let img = video_still(path, w)?.to_rgba8();
        let img = if sigma > 0.0 { image::imageops::fast_blur(&img, sigma) } else { img };
        set_luma(mean_luma(img.as_raw()));
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let size = vec2(img.width() as f32, img.height() as f32);
        return Ok((vec![(ctx.load_texture(name, ci, egui::TextureOptions::LINEAR), 0.0)], size, None));
    }
    let mut vf = format!("fps=30,scale={w}:{h}");
    if sigma > 0.0 {
        vf += &format!(",gblur=sigma={sigma:.2}");
    }
    let mut child = hidden(Command::new(tool("ffmpeg")).args(["-hide_banner", "-loglevel", "error", "-threads", if w <= 1280 && sw <= 1280 { "1" } else { "2" }, "-stream_loop", "-1", "-i"]).arg(path).args(["-an", "-filter_threads", "1", "-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))
        .spawn()
        .map_err(ffmpeg_missing)?;
    let mut out = child.stdout.take().ok_or_else(|| anyhow::anyhow!("ffmpeg"))?;
    let tex = ctx.load_texture(name, egui::ColorImage::filled([w as usize, h as usize], Color32::BLACK), egui::TextureOptions::LINEAR);
    let (paused, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (mut t, p2, s2, ctx2) = (tex.clone(), paused.clone(), stop.clone(), ctx.clone());
    std::thread::spawn(move || {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let frame = Duration::from_micros(33_333);
        let mut next = std::time::Instant::now();
        let mut n_frame = 0u32;
        while !s2.load(Ordering::Relaxed) {
            if p2.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(80));
                next = std::time::Instant::now();
                continue;
            }
            if out.read_exact(&mut buf).is_err() {
                break;
            }
            n_frame += 1;
            if n_frame % 15 == 1 {
                set_luma(mean_luma(&buf));
            }
            t.set(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &buf), egui::TextureOptions::LINEAR);
            ctx2.request_repaint();
            next += frame;
            let now = std::time::Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
        }
    });
    Ok((vec![(tex, 0.0)], size, Some(Video { child, paused, stop })))
}
