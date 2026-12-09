//! The mini player above the tabs, and the full player over everything (cover, lyrics,
//! comments; seek bar and buttons).

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};
use soundpuff_core::i18n::tl;
use soundpuff_core::lyrics;
use soundpuff_core::queue::Repeat;
use soundpuff_core::themes;

use super::screens::{cover, one_line};
use super::style::*;
use super::{App, Load, NpTab};

/// The mini player: a pill floating over the page, play in a white disc on the left, the
/// song in the middle, the heart on the right; a thin line under it shows how far through.
pub fn mini(app: &mut App, ui: &mut Ui, r: Rect) {
    let snap = app.snap();
    let Some(t) = snap.track.clone() else { return };
    let ctx = ui.ctx().clone();
    let th = themes::current();
    let round = r.height() / 2.0;
    ui.painter().rect_filled(r, round, rgb(th.menu));
    ui.painter().rect_stroke(r, round, egui::Stroke::new(1.0, faint().gamma_multiply(0.35)), egui::StrokeKind::Inside);
    let frac = progress(snap.pos, &t);
    let disc = Rect::from_center_size(pos2(r.left() + round, r.center().y), vec2(r.height() - 18.0, r.height() - 18.0));
    ui.painter().circle_filled(disc.center(), disc.width() / 2.0, text());
    // How far through: a ring around the play button, filling clockwise from the top.
    let ring_r = disc.width() / 2.0 + 3.5;
    ui.painter().circle_stroke(disc.center(), ring_r, egui::Stroke::new(3.0, faint().gamma_multiply(0.45)));
    if frac > 0.0 {
        let n = ((64.0 * frac).ceil() as usize).max(2);
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * k as f32 / n as f32;
                disc.center() + vec2(a.cos(), a.sin()) * ring_r
            })
            .collect();
        ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(3.0, accent())));
    }
    play_glyph(ui, disc.center(), 14.0, snap.paused, snap.loading, rgb(th.bg));
    let heart = Rect::from_center_size(pos2(r.right() - round, r.center().y), vec2(TOUCH, TOUCH));
    let x = disc.right() + S_M;
    let w = heart.left() - x - S_S;
    let g = one_line(ui, &t.title, 15.0, text(), w);
    g.put(ui, pos2(x, r.top() + 9.0), text());
    let g = one_line(ui, &t.artist, 13.0, dim(), w);
    g.put(ui, pos2(x, r.top() + 31.0), dim());
    let liked = app.liked.contains(&t.id);
    if app.signed_in() {
        soundpuff_core::icons::paint(ui.painter(), if liked { soundpuff_core::icons::HEART_FILL } else { soundpuff_core::icons::HEART }, heart.center(), 24.0, if liked { accent() } else { text() });
    }

    let body = ui.interact(r, ui.scope_id().with("mini"), Sense::click_and_drag());
    let pr = ui.interact(disc.expand(4.0), ui.scope_id().with("mini-play"), Sense::click());
    let hr = ui.interact(heart, ui.scope_id().with("mini-like"), Sense::click());
    if pr.clicked() {
        app.toggle_pause();
    } else if hr.clicked() && app.signed_in() {
        app.toggle_like(&ctx, t.id);
    } else if body.drag_delta().x.abs() > 30.0 && body.drag_stopped() {
        // A swipe sideways: next or previous.
        if body.drag_delta().x < 0.0 { app.next(&ctx) } else { app.prev(&ctx) }
    } else if body.clicked() || body.drag_delta().y < -6.0 {
        app.nav.open_player();
    }
}

fn progress(pos: f64, t: &soundpuff_core::api::Track) -> f32 {
    let len = t.duration_ms as f64 / 1000.0;
    if len > 0.0 { (pos / len).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

/// ▶ / ❚❚, or a spinner while the song loads.
pub fn play_glyph(ui: &Ui, c: egui::Pos2, size: f32, paused: bool, loading: bool, col: Color32) {
    let p = ui.painter();
    if loading {
        let t = ui.ctx().input(|i| i.time) as f32;
        let r = size * 0.7;
        for k in 0..8 {
            let a = t * 6.0 + k as f32 * std::f32::consts::TAU / 8.0;
            p.circle_filled(c + vec2(a.cos(), a.sin()) * r, 2.2, col.gamma_multiply(k as f32 / 8.0));
        }
        ui.ctx().request_repaint();
    } else if paused {
        let s = size * 0.6;
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-s * 0.7, -s), c + vec2(s, 0.0), c + vec2(-s * 0.7, s)], col, egui::Stroke::NONE));
    } else {
        let (w, h) = (size * 0.22, size * 0.6);
        p.rect_filled(Rect::from_center_size(c - vec2(w * 1.1, 0.0), vec2(w, h * 2.0)), 1.5, col);
        p.rect_filled(Rect::from_center_size(c + vec2(w * 1.1, 0.0), vec2(w, h * 2.0)), 1.5, col);
    }
}

fn mmss(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn full(app: &mut App, ui: &mut Ui, frame: &mut eframe::Frame, full: Rect, safe: Rect) {
    let snap = app.snap();
    let Some(t) = snap.track.clone() else {
        if app.nav.player_open() {
            app.nav.back();
        }
        return;
    };
    let ctx = ui.ctx().clone();
    // It covers the page: nothing under it reacts. A pull downward on it (anywhere that
    // isn't a control) slides it away; let go past a third of the way, or flicked, and it closes.
    let block = ui.interact(full, ui.scope_id().with("np-block"), Sense::click_and_drag());
    let layer = ui.layer_id();
    let first = ctx.graphics_mut(|g| g.entry(layer).next_idx());
    if block.dragged() {
        app.np_drag = (app.np_drag + block.drag_delta().y).max(0.0);
    } else if block.drag_stopped() {
        let fling = ctx.input(|i| i.pointer.velocity().y) > 900.0;
        if app.np_drag > full.height() / 3.0 || (fling && app.np_drag > 24.0) {
            // It goes on down from where the finger left it.
            app.np_show = (1.0 - app.np_drag / full.height()).clamp(0.0, 1.0);
            app.np_vel = -(ctx.input(|i| i.pointer.velocity().y) / full.height()).max(0.0);
            app.np_drag = 0.0;
            app.nav.back();
            return;
        }
    } else if app.np_drag > 0.0 {
        // Spring back.
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        app.np_drag *= (-dt * 14.0).exp();
        if app.np_drag < 0.5 {
            app.np_drag = 0.0;
        }
        ctx.request_repaint();
    }
    let pulled = app.np_drag + app.np_slide;
    let th = themes::current();
    ui.painter().rect_filled(full, 0.0, rgb(th.bg));
    themes::paint_wash(th, ui.painter(), full);
    app.paint_backdrop(ui, frame, full, true);

    // Top: close, and the three tabs.
    let top = Rect::from_min_size(safe.min, vec2(safe.width(), 52.0));
    let close = Rect::from_min_size(top.min, vec2(56.0, 52.0));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::DOWN, close.center(), 28.0, text());
    if ui.interact(close, ui.scope_id().with("np-close"), Sense::click()).clicked() {
        app.nav.back();
    }
    let tabs = [(NpTab::Art, tl("再生中")), (NpTab::Lyrics, tl("歌詞")), (NpTab::Queue, tl("次に再生")), (NpTab::Comments, tl("コメント")), (NpTab::About, tl("概要"))];
    // Five tabs share the row after the close button; the row scrolls if a language's names don't fit.
    let font = FontId::proportional(14.0);
    let widths: Vec<f32> = tabs.iter().map(|(_, n)| ui.painter().layout_no_wrap(n.to_string(), font.clone(), text()).size().x + 16.0).collect();
    // Centred on the screen, as far as the close button allows.
    let total: f32 = widths.iter().sum();
    let extra = 0.0;
    let mut x = (top.center().x - total / 2.0).max(top.left() + 52.0);
    for (k, (tab, name)) in tabs.into_iter().enumerate() {
        let cell = Rect::from_min_size(pos2(x, top.top()), vec2(widths[k] + extra, 52.0));
        x += cell.width();
        let on = app.np_tab == tab;
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, name, font.clone(), if on { text() } else { faint() });
        if on {
            ui.painter().rect_filled(Rect::from_center_size(pos2(cell.center().x, cell.bottom() - 8.0), vec2(24.0, 3.0)), 1.5, accent());
        }
        if ui.interact(cell, ui.scope_id().with(("np-tab", k)), Sense::click()).clicked() {
            app.np_tab = tab;
            app.want_np_tab(&ctx);
        }
    }

    // Bottom: title, seek bar, buttons.
    let controls_h = 210.0;
    let bottom = Rect::from_min_max(pos2(safe.left() + 24.0, safe.bottom() - controls_h), pos2(safe.right() - 24.0, safe.bottom() - 12.0));
    let middle = Rect::from_min_max(pos2(safe.left(), top.bottom() + 8.0), pos2(safe.right(), bottom.top() - 8.0));

    match app.np_tab {
        NpTab::Art => {
            let side = middle.width().min(middle.height()) - 48.0;
            let pic = Rect::from_center_size(middle.center(), vec2(side, side));
            let url = t.artwork.as_ref().map(|u| u.replace("-large.", "-t500x500."));
            cover(app, ui, pic, url.as_deref().or(t.artwork.as_deref()), 12.0);
        }
        NpTab::Lyrics => lyrics_view(app, ui, middle, snap.pos),
        NpTab::Comments => comments_view(app, ui, middle),
        NpTab::Queue => queue_view(app, ui, middle),
        NpTab::About => about_view(app, ui, middle, &t),
    }

    // Title and artist, and the heart.
    let heart = Rect::from_min_size(pos2(bottom.right() - TOUCH, bottom.top()), vec2(TOUCH, TOUCH));
    let g = one_line(ui, &t.title, 20.0, text(), bottom.width() - TOUCH - 8.0);
    g.put(ui, bottom.min, text());
    let g = one_line(ui, &t.artist, 15.0, dim(), bottom.width() - TOUCH - 8.0);
    let artist_at = bottom.min + vec2(0.0, 28.0);
    g.put(ui, artist_at, dim());
    // The artist's name opens their page.
    let artist_r = Rect::from_min_size(artist_at - vec2(0.0, 6.0), g.size() + vec2(8.0, 12.0));
    if t.uploader.id != 0 && ui.interact(artist_r, ui.scope_id().with("np-artist"), Sense::click()).clicked() {
        let ctx = ui.ctx().clone();
        app.open_user(&ctx, t.uploader.clone());
    }
    if app.signed_in() {
        let liked = app.liked.contains(&t.id);
        soundpuff_core::icons::paint(ui.painter(), if liked { soundpuff_core::icons::HEART_FILL } else { soundpuff_core::icons::HEART }, heart.center(), 26.0, if liked { accent() } else { text() });
        if ui.interact(heart, ui.scope_id().with("np-like"), Sense::click()).clicked() {
            app.toggle_like(&ctx, t.id);
        }
    }

    // Seek bar: drag anywhere along it.
    let len = t.duration_ms as f64 / 1000.0;
    let bar = Rect::from_min_size(pos2(bottom.left(), bottom.top() + 66.0), vec2(bottom.width(), 32.0));
    let br = ui.interact(bar, ui.scope_id().with("np-seek"), Sense::click_and_drag());
    let pos = snap.pos;
    let mut frac = if len > 0.0 { (pos / len).clamp(0.0, 1.0) as f32 } else { 0.0 };
    if let Some(p) = br.interact_pointer_pos() {
        frac = ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
    }
    if br.drag_stopped() || br.clicked() {
        app.seek(frac as f64 * len);
    }
    let line = Rect::from_center_size(bar.center(), vec2(bar.width(), 4.0));
    ui.painter().rect_filled(line, 2.0, faint().gamma_multiply(0.5));
    ui.painter().rect_filled(Rect::from_min_max(line.min, pos2(line.left() + line.width() * frac, line.bottom())), 2.0, text());
    ui.painter().circle_filled(pos2(line.left() + line.width() * frac, line.center().y), if br.dragged() { 9.0 } else { 6.0 }, text());
    let shown = if br.dragged() { frac as f64 * len } else { pos };
    ui.painter().text(pos2(bar.left(), bar.bottom() + 6.0), Align2::LEFT_TOP, mmss(shown), FontId::proportional(12.0), dim());
    ui.painter().text(pos2(bar.right(), bar.bottom() + 6.0), Align2::RIGHT_TOP, mmss(len), FontId::proportional(12.0), dim());

    // Shuffle, previous, play, next, repeat.
    let y = bottom.bottom() - 40.0;
    let step = bottom.width() / 5.0;
    let at = |k: f32| pos2(bottom.left() + step * (k + 0.5), y);
    let hit = |k: f32, s: f32| Rect::from_center_size(at(k), vec2(s, s));
    let shuffle_on = snap.shuffle;
    let repeat = snap.repeat;
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SHUFFLE, at(0.0), 22.0, if shuffle_on { accent() } else { dim() });
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::PREV, at(1.0), 28.0, text());
    ui.painter().circle_filled(at(2.0), 34.0, text());
    play_glyph(ui, at(2.0), 22.0, snap.paused, snap.loading, rgb(th.bg));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::NEXT, at(3.0), 28.0, text());
    let rep_icon = if repeat == Repeat::One { soundpuff_core::icons::REPEAT_ONE } else { soundpuff_core::icons::REPEAT };
    soundpuff_core::icons::paint(ui.painter(), rep_icon, at(4.0), 22.0, if repeat == Repeat::Off { dim() } else { accent() });
    if ui.interact(hit(0.0, TOUCH), ui.scope_id().with("np-shuf"), Sense::click()).clicked() {
        app.toggle_shuffle();
    }
    if ui.interact(hit(1.0, TOUCH + 8.0), ui.scope_id().with("np-prev"), Sense::click()).clicked() {
        app.prev(&ctx);
    }
    if ui.interact(hit(2.0, 72.0), ui.scope_id().with("np-play"), Sense::click()).clicked() {
        app.toggle_pause();
    }
    if ui.interact(hit(3.0, TOUCH + 8.0), ui.scope_id().with("np-next"), Sense::click()).clicked() {
        app.next(&ctx);
    }
    if ui.interact(hit(4.0, TOUCH), ui.scope_id().with("np-rep"), Sense::click()).clicked() {
        app.cycle_repeat();
    }
    // Everything drawn above follows the finger down.
    if pulled > 0.0 {
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let end = list.next_idx();
            list.transform_range(first, end, egui::emath::TSTransform::from_translation(vec2(0.0, pulled)));
        });
    }
}

/// The line to keep in view for `pos` seconds into the song (None before the first).
pub fn lyric_scroll_target(lines: &[lyrics::Line], pos: f64) -> Option<usize> {
    lyrics::line_at(lines, pos)
}

fn lyrics_view(app: &mut App, ui: &mut Ui, r: Rect, pos: f64) {
    let Some((_, l)) = &app.lyrics else { return };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(24.0, 0.0))));
    child.set_clip_rect(r);
    let ui = &mut child;
    match l {
        Load::Loading | Load::Idle => {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.spinner());
        }
        Load::Failed(_) => {}
        Load::Ready(found) => {
            let Some(best) = found.first() else {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| ui.label(egui::RichText::new(tl("歌詞が見つかりませんでした")).color(dim())));
                return;
            };
            if !best.synced() {
                super::screens::vscroll(ui.ctx()).id_salt("lyr-plain").auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(egui::RichText::new(&best.plain).size(18.0).color(text()));
                });
                return;
            }
            let now = lyric_scroll_target(&best.lines, pos);
            let mut seek_to = None;
            let accent_glow = themes::current().lyr_accent_glow;
            // A drag or wheel over the lyrics frees them from the song.
            let (dragging, wheel) = ui.input(|i| (i.pointer.is_decidedly_dragging() && i.pointer.press_origin().is_some_and(|p| r.contains(p)), i.smooth_scroll_delta.y != 0.0 && i.pointer.hover_pos().is_some_and(|p| r.contains(p))));
            if dragging || wheel {
                app.lyr_free = true;
            }
            let free = app.lyr_free;
            let base = ui.scope_id().with("lyr-anim");
            let mut area = super::screens::vscroll(ui.ctx()).id_salt("lyr").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if let (false, Some(v)) = (free, app.lyr_pos) {
                area = area.vertical_scroll_offset(v);
            }
            // Before the first line or on a blank one, follow the next sung line instead.
            let focus = best.lines.iter().enumerate().skip(now.unwrap_or(0)).find(|(_, l)| !l.gap).map(|(k, _)| k);
            // Apple Music's way: the list jumps to its new place, but every line slides there on
            // its own spring (a slight overshoot), the ones further down a moment later.
            let (now_t, dt) = ui.input(|i| (i.time, i.stable_dt.min(0.05)));
            let n_lines = best.lines.len();
            let mut moving = false;
            let mut shift = vec![0.0f32; n_lines];
            match (free, app.lyr_pos) {
                (false, Some(t)) => {
                    if app.lyr_spring.len() != n_lines {
                        // Back from scrolling by hand (marked by a negative time): slide from there.
                        let from = if app.lyr_wave.2 < 0.0 { app.lyr_wave.1 } else { t };
                        app.lyr_spring = vec![(from, 0.0); n_lines];
                        app.lyr_wave = (from, t, now_t);
                    }
                    if (t - app.lyr_wave.1).abs() > 0.5 {
                        app.lyr_wave = (app.lyr_wave.1, t, now_t);
                    }
                    let (prev, _, since) = app.lyr_wave;
                    let f = focus.unwrap_or(0) as f32;
                    let w = std::f32::consts::TAU / 0.55;
                    let zeta = 0.8;
                    for (k, (x, v)) in app.lyr_spring.iter_mut().enumerate() {
                        let delay = ((k as f32 - f + 1.0).max(0.0) * 0.04).min(0.32) as f64;
                        let goal = if now_t - since < delay { prev } else { t };
                        let steps = 4;
                        let h = dt / steps as f32;
                        for _ in 0..steps {
                            let a = -w * w * (*x - goal) - 2.0 * zeta * w * *v;
                            *v += a * h;
                            *x += *v * h;
                        }
                        if (*x - t).abs() > 0.3 || v.abs() > 1.0 || goal != t {
                            moving = true;
                        } else {
                            *x = t;
                            *v = 0.0;
                        }
                        shift[k] = t - *x;
                    }
                }
                _ => app.lyr_spring.clear(),
            }
            if moving {
                ui.ctx().request_repaint();
            }
            let out = area.show(ui, |ui| {
                // Enough room above that even the first line can sit at the focus point.
                ui.add_space(r.height() * 0.4);
                let w = ui.available_width();
                let mut target = None;
                for (k, line) in best.lines.iter().enumerate() {
                    if line.gap {
                        ui.add_space(18.0);
                        continue;
                    }
                    let on = Some(k) == now;
                    // Size and colour ease between lines instead of jumping.
                    let t = ui.ctx().animate_bool_with_time(base.with(k), on, 0.35);
                    let t = t * t * (3.0 - 2.0 * t);
                    let hi = if accent_glow { accent() } else { text() };
                    let col = faint().lerp_to_gamma(hi, t);
                    let size = 21.0 + 3.0 * t;
                    // The room it takes is that of its biggest size, and the narrower width at a
                    // smaller size keeps the line breaks where they are: growing or shrinking moves
                    // nothing else (a two-line lyric used to jolt everything under it).
                    let full = ui.painter().layout(line.text.clone(), bold(24.0), col, w);
                    let g = ui.painter().layout(line.text.clone(), bold(size), col, w * size / 24.0 + 1.0);
                    let (lr, resp) = ui.allocate_exact_size(vec2(w, full.size().y), Sense::click());
                    // Apple Music's blur on the lines not sung now (stronger further away;
                    // none while scrolling by hand): the line drawn faint, eight times around.
                    let at = lr.min + vec2(0.0, shift[k]);
                    let far = now.or(focus).map_or(1.0, |n| (k as f32 - n as f32).abs()).min(3.0);
                    let blur = if free { 0.0 } else { (1.0 - t) * far * 0.7 };
                    if blur < 0.3 {
                        ui.painter().galley(at, g, col);
                    } else {
                        // Two rings (full and half radius), so it reads as soft, not doubled.
                        let ring = col.gamma_multiply(0.11);
                        for (r, n) in [(blur, 10), (blur * 0.5, 6)] {
                            for i in 0..n {
                                let a = i as f32 * std::f32::consts::TAU / n as f32 + r;
                                ui.painter().galley_with_override_text_color(at + vec2(a.cos(), a.sin()) * r, g.clone(), ring);
                            }
                        }
                        ui.painter().galley_with_override_text_color(at, g, col.gamma_multiply(0.25));
                    }
                    if resp.clicked() {
                        seek_to = Some(line.start);
                    }
                    if Some(k) == focus {
                        target = Some(lr);
                    }
                    ui.add_space(14.0);
                }
                ui.add_space(r.height() * 0.5);
                target
            });
            if !free {
                if let Some(lr) = out.inner {
                    // Glide toward the current line, keeping it a little above the middle.
                    let want = (out.state.unclamped_offset().y + lr.center().y - (r.top() + r.height() * 0.4)).max(0.0);
                    // The list itself goes straight there; the lines' springs do the moving.
                    if app.lyr_pos.is_none_or(|p| (p - want).abs() > 0.5) {
                        ui.ctx().request_repaint();
                    }
                    app.lyr_pos = Some(want);
                }
            } else {
                app.lyr_pos = None;
                let y = out.state.offset().y;
                app.lyr_wave = (y, y, -1.0);
                // "Back to now", as the official app.
                let br = Rect::from_center_size(pos2(r.center().x, r.bottom() - 34.0), vec2(176.0, 40.0));
                let p = ui.painter_at(r);
                p.rect_filled(br, 20.0, rgb(themes::current().menu));
                p.text(br.center(), Align2::CENTER_CENTER, tl("今の歌詞に戻る"), bold(14.0), text());
                if ui.interact(br, ui.scope_id().with("lyr-back"), Sense::click()).clicked() {
                    app.lyr_free = false;
                }
            }
            if let Some(at) = seek_to {
                app.seek(at);
            }
        }
    }
}

/// What plays next: the queue from the current song on; a tap plays that one.
fn queue_view(app: &mut App, ui: &mut Ui, r: Rect) {
    let (items, at) = {
        let pb = crate::playback::lock(&app.pb);
        (pb.queue.items().to_vec(), pb.queue.index().unwrap_or(0))
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
    child.set_clip_rect(r);
    let ui = &mut child;
    if items.len() <= at + 1 {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| ui.label(egui::RichText::new(tl("次に再生する曲はありません")).color(dim())));
        return;
    }
    let mut pick = None;
    super::screens::vscroll(ui.ctx()).id_salt("np-queue").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("  {}", tl("再生中"))).size(13.0).color(dim()));
        super::screens::track_row(app, ui, &items[at], true);
        ui.add_space(8.0);
        ui.label(egui::RichText::new(format!("  {}", tl("次に再生"))).size(13.0).color(dim()));
        for (i, t) in items.iter().enumerate().skip(at + 1) {
            if super::screens::track_row(app, ui, t, false) {
                pick = Some(i);
            }
        }
        ui.add_space(12.0);
    });
    if let Some(i) = pick {
        crate::playback::lock(&app.pb).jump(i);
    }
}

/// About the song: counts, when it went up, its genre, and the uploader's description.
fn about_view(app: &mut App, ui: &mut Ui, r: Rect, t: &soundpuff_core::api::Track) {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(24.0, 0.0))));
    child.set_clip_rect(r);
    let ui = &mut child;
    let mut link = None;
    super::screens::vscroll(ui.ctx()).id_salt("np-about").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(8.0);
        // The counts in one quiet line, icon and number, as SoundCloud's own track page.
        let stats = [(None, t.plays), (Some(soundpuff_core::icons::HEART), t.likes), (Some(soundpuff_core::icons::REPEAT), t.reposts), (Some(soundpuff_core::icons::COMMENT), t.comments)];
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let mut x = row.left();
        for (icon, n) in stats {
            let c = pos2(x + 7.0, row.center().y);
            match icon {
                Some(i) => soundpuff_core::icons::paint(ui.painter(), i, c, 15.0, dim()),
                None => play_glyph(ui, c, 6.0, true, false, dim()),
            }
            let r = ui.painter().text(pos2(x + 19.0, row.center().y), Align2::LEFT_CENTER, soundpuff_core::fmt_count(n), super::style::bold(14.0), text());
            x = r.right() + 18.0;
        }
        ui.add_space(10.0);
        // When it went up, and its genre as a small tag.
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        let mut x = row.left();
        if !t.created.is_empty() {
            let r = ui.painter().text(pos2(x, row.center().y), Align2::LEFT_CENTER, soundpuff_core::ago(&t.created), FontId::proportional(13.0), dim());
            x = r.right() + 10.0;
        }
        if !t.genre.is_empty() {
            let g = ui.painter().layout_no_wrap(t.genre.clone(), FontId::proportional(12.0), text());
            let tag = Rect::from_min_size(pos2(x, row.center().y - 12.0), vec2(g.size().x + 20.0, 24.0));
            ui.painter().rect_filled(tag, 12.0, text().gamma_multiply(0.12));
            ui.painter().galley(pos2(tag.left() + 10.0, tag.center().y - g.size().y / 2.0), g, text());
        }
        ui.add_space(14.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, faint().gamma_multiply(0.3));
        ui.add_space(14.0);
        if t.description.is_empty() {
            ui.label(egui::RichText::new(tl("説明はありません")).size(15.0).color(faint()));
        } else {
            let w = ui.available_width();
            if let Some(l) = soundpuff_core::emoji::wrapped_links(ui, &t.description, FontId::proportional(15.0), text(), accent(), w) {
                link = Some(l);
            }
        }
        ui.add_space(16.0);
    });
    if let Some(l) = link {
        let ctx = ui.ctx().clone();
        app.open_link(&ctx, &l);
    }
}

fn comments_view(app: &mut App, ui: &mut Ui, r: Rect) {
    let Some((_, c)) = &app.comments else { return };
    let mut link = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(16.0, 0.0))));
    child.set_clip_rect(r);
    let ui = &mut child;
    match c {
        Load::Loading | Load::Idle => {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.spinner());
        }
        Load::Failed(e) => {
            ui.label(egui::RichText::new(e.chars().take(120).collect::<String>()).color(faint()));
        }
        Load::Ready(list) => {
            if list.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| ui.label(egui::RichText::new(tl("コメントはまだありません")).color(dim())));
                return;
            }
            let list = list.clone();
            let mut who = None;
            super::screens::vscroll(ui.ctx()).id_salt("comments").auto_shrink([false, false]).show(ui, |ui| {
                for (ci, c) in list.iter().enumerate() {
                    // Picture on the left; name and time on the first line beside it, the
                    // comment below the name. The picture and name open their page.
                    let full_w = ui.available_width();
                    let top = ui.cursor().min;
                    let pic = Rect::from_min_size(top, vec2(36.0, 36.0));
                    let tx = pic.right() + 12.0;
                    let tw = (full_w - 48.0).max(40.0);
                    let at = c.at_ms.map(|ms| format!("· {}", mmss(ms as f64 / 1000.0))).unwrap_or_default();
                    let at_g = ui.painter().layout_no_wrap(at, egui::FontId::proportional(12.0), dim());
                    let name = super::screens::job_line(ui, &[(&c.user, super::style::bold(13.0), dim())], tw - at_g.size().x - 8.0, 1);
                    let name_r = Rect::from_min_size(pos2(tx, top.y), name.size());
                    // The comment, laid out below the name in its own column.
                    let mut col = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(tx, top.y + name.size().y + 4.0), vec2(tw, 10_000.0))));
                    if let Some(l) = soundpuff_core::emoji::wrapped_links(&mut col, &c.body, egui::FontId::proportional(15.0), text(), accent(), tw) {
                        link = Some(l);
                    }
                    let body_bottom = col.min_rect().bottom();
                    let row = Rect::from_min_max(top, pos2(top.x + full_w, body_bottom.max(pic.bottom())));
                    ui.allocate_rect(row, Sense::hover());
                    cover(app, ui, pic, c.avatar.as_deref(), 18.0);
                    name.put(ui, name_r.min, dim());
                    ui.painter().galley(pos2(name_r.right() + 6.0, name_r.center().y - at_g.size().y / 2.0), at_g, dim());
                    let tap = ui.interact(pic.union(name_r), ui.scope_id().with(("c-who", ci)), Sense::click());
                    if tap.clicked() {
                        who = Some(c.who.clone());
                    }
                    ui.add_space(16.0);
                }

            });
            if let Some(u) = who {
                let ctx = ui.ctx().clone();
                // Opening their page closes the player (Nav::push does).
                app.open_user(&ctx, u);
            }
        }
    }
    if let Some(l) = link {
        let ctx = ui.ctx().clone();
        app.open_link(&ctx, &l);
    }
}
