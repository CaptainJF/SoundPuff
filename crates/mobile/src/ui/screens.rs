//! The pages under the bottom tabs: Home, Search, Library, an opened list, Settings.

use egui::{Align2, FontId, Rect, RichText, Sense, Ui, pos2, vec2};
use soundpuff_core::api::{Card, FeedItem, Playlist, Tab, Target, Track, User};
use soundpuff_core::i18n::{Lang, tl};
use soundpuff_core::themes;

use super::nav::Screen;
use super::style::*;
use super::{App, Load, Msg};
use crate::platform;

pub fn page(app: &mut App, ui: &mut Ui) {
    let screen = app.nav.top().clone();
    match screen {
        Screen::Home => home(app, ui),
        Screen::Feed => feed(app, ui),
        Screen::Search => search(app, ui),
        Screen::Library => library(app, ui),
        Screen::List(i) => list(app, ui, i),
        Screen::User(i) => profile(app, ui, i as usize),
        Screen::Settings => settings(app, ui),
    }
}

/// A page's title, with an optional button on the right; true when it was tapped.
fn header(ui: &mut Ui, title: &str, button: Option<&'static str>) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    ui.painter().text(pos2(r.left() + PAD, r.center().y), Align2::LEFT_CENTER, title, bold(26.0), text());
    let Some(b) = button else { return false };
    let hit = Rect::from_center_size(pos2(r.right() - 32.0, r.center().y), vec2(TOUCH, TOUCH));
    soundpuff_core::icons::paint(ui.painter(), b, hit.center(), 24.0, dim());
    ui.interact(hit, ui.scope_id().with(("hdr", title)), Sense::click()).clicked()
}

/// Back arrow and a title, for pages opened from another.
fn back_header(app: &mut App, ui: &mut Ui, title: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let hit = Rect::from_min_size(r.min, vec2(56.0, 56.0));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::BACK, hit.center(), 24.0, text());
    if ui.interact(hit, ui.scope_id().with("back"), Sense::click()).clicked() {
        app.nav.back();
    }
    let g = one_line(ui, title, 20.0, text(), r.width() - 72.0);
    g.put(ui, pos2(r.left() + 56.0, r.center().y - g.size().y / 2.0), text());
}

/// Spinner, error with Retry, or nothing (ready). True when Retry was tapped.
fn status<T>(ui: &mut Ui, l: &Load<T>) -> bool {
    match l {
        Load::Loading => {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| ui.spinner());
            false
        }
        Load::Failed(e) => {
            ui.add_space(32.0);
            let mut again = false;
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(tl("読み込めませんでした")).color(text()).size(16.0));
                ui.label(RichText::new(short(e)).color(faint()).size(12.0));
                ui.add_space(8.0);
                again = ui.add(egui::Button::new(tl("もう一度")).min_size(vec2(120.0, TOUCH))).clicked();
            });
            again
        }
        _ => false,
    }
}

fn short(e: &str) -> String {
    e.chars().take(140).collect()
}

fn home(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if home_header(app, ui) {
        app.nav.push(Screen::Settings);
    }
    if app.home.idle() {
        app.load_home(&ctx);
    }
    if app.signed_in() && app.me.ready().is_some() {
        app.load_home_extras(&ctx);
    }
    vscroll(ui.ctx()).id_salt("home").auto_shrink([false, false]).show(ui, |ui| {
        if app.signed_in() {
            likes_banner(app, ui);
            recent_grid(app, ui);
        }
        if status(ui, &app.home) {
            app.load_home(&ctx);
        }
        let shelves = app.home.ready().cloned().unwrap_or_default();
        for (k, s) in shelves.iter().enumerate() {
            ui.add_space(S_L);
            section_title(ui, &s.title);
            ui.add_space(S_M);
            if s.urn.contains("trending-by-genre") {
                genre_shelf(app, ui, s);
                continue;
            }
            hrow(ui, ("shelf", k), |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(PAD);
                    for c in &s.items {
                        if card(app, ui, c) {
                            app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                        }
                        ui.add_space(S_M);
                    }
                    ui.add_space(PAD);
                });
            });
        }
        ui.add_space(S_L);
    });
}

/// Trending by genre, as the official app: the genres as outlined chips, and under them the
/// picked genre's tracks three to a column, the columns side by side with the next peeking in.
fn genre_shelf(app: &mut App, ui: &mut Ui, s: &soundpuff_core::api::Shelf) {
    let ctx = ui.ctx().clone();
    if s.items.is_empty() {
        return;
    }
    app.genre_pick = app.genre_pick.min(s.items.len() - 1);
    // The chips, as the official app: 31 pt high, a hairline outline (gold for the picked one),
    // 8 pt apart, starting on the page margin.
    let gold = egui::Color32::from_rgb(242, 196, 64);
    let mut picked = None;
    hrow(ui, "genre-chips", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(PAD);
            for (k, c) in s.items.iter().enumerate() {
                let on = k == app.genre_pick;
                let g = ui.painter().layout_no_wrap(c.title.clone(), bold(15.0), text());
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 31.0), Sense::click());
                ui.painter().rect_stroke(r.shrink(0.5), 15.5, egui::Stroke::new(1.0, if on { gold } else { faint() }), egui::StrokeKind::Inside);
                ui.painter().galley(r.center() - g.size() / 2.0, g, if on { gold } else { text() });
                if resp.clicked() {
                    picked = Some(k);
                }
                ui.add_space(8.0);
            }
            ui.add_space(PAD);
        });
    });
    if let Some(k) = picked {
        app.genre_pick = k;
    }
    ui.add_space(17.0);
    // Its tracks, fetched the first time it's picked.
    let c = &s.items[app.genre_pick];
    if !app.genre_tracks.contains_key(&c.title) {
        app.genre_tracks.insert(c.title.clone(), Load::Loading);
        let (title, target) = (c.title.clone(), c.target.clone());
        app.spawn(&ctx, move |a| a.card_tracks(&target), move |r| Msg::Genre(title, r));
    }
    let load = &app.genre_tracks[&c.title];
    if !matches!(load, Load::Ready(_)) {
        status(ui, load);
        return;
    }
    let list = load.ready().cloned().unwrap_or_default();
    let shown = &list[..list.len().min(18)];
    let playing = app.snap().track.map(|t| t.id);
    // Three to a column; a column is the page less 43 pt, so the next one shows at the edge,
    // and the list moves a column at a time. Rows 64 pt apart, 47 pt covers, the text 12 pt on.
    const ROW: f32 = 64.0;
    const ART: f32 = 47.0;
    // The screen's width, not the page's (which something wide could stretch).
    let stride = ui.clip_rect().width().min(ui.available_width()) - 43.0;
    let col_w = stride - PAD;
    let mut play = None;
    hrow_snap(ui, ("genre-tracks", app.genre_pick), Some(stride), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(PAD);
            for (ci, col) in shown.chunks(3).enumerate() {
                let (r, _) = ui.allocate_exact_size(vec2(col_w, ROW * 3.0 - (ROW - ART)), Sense::hover());
                for (ri, t) in col.iter().enumerate() {
                    let row = Rect::from_min_size(pos2(r.left(), r.top() + ROW * ri as f32), vec2(col_w, ART));
                    let resp = ui.interact(row, ui.scope_id().with(("gt", ci, ri)), Sense::click());
                    if resp.is_pointer_button_down_on() {
                        ui.painter().rect_filled(row.expand(4.0), 4.0, faint().gamma_multiply(0.2));
                    }
                    let pic = Rect::from_min_size(row.min, vec2(ART, ART));
                    cover(app, ui, pic, t.artwork.as_deref(), 2.0);
                    let x = pic.right() + 12.0;
                    let w = row.right() - x - 44.0;
                    let col_c = if playing == Some(t.id) { accent() } else { text() };
                    let more = more_button(app, ui, pos2(row.right() - 20.0, row.center().y), ("g", ci, ri), t);
                    let g = job_line(ui, &[(&t.title, bold(15.0), col_c)], w, 1);
                    g.put(ui, pos2(x, row.top() + 14.0 - g.size().y / 2.0), col_c);
                    let g = one_line(ui, &t.artist, 15.0, dim(), w);
                    g.put(ui, pos2(x, row.top() + 32.0 - g.size().y / 2.0), dim());
                    if resp.clicked() && !more {
                        play = Some(ci * 3 + ri);
                    }
                }
                ui.add_space(PAD);
            }
            ui.add_space(43.0 - PAD);
        });
    });
    if let Some(i) = play {
        app.play_list(&ctx, list, i);
    }
}

/// A section's title: large and bold, on the page's left margin.
fn section_title(ui: &mut Ui, title: &str) {
    // Wrapped to the screen: a long one ("Mixed for <a long name>") laid out on one line made
    // the whole page wider than the screen, and rows sized from it ran off the edge.
    let w = ui.clip_rect().width().min(ui.available_width()) - PAD * 2.0;
    let g = job_line(ui, &[(title, bold(22.0), text())], w, 2);
    let (r, _) = ui.allocate_exact_size(vec2(w + PAD * 2.0, g.size().y), Sense::hover());
    g.put(ui, pos2(r.left() + PAD, r.top()), text());
}

/// Home's top row: the account's picture on the left (or the app's name), settings on the right.
/// True when settings was tapped.
fn home_header(app: &mut App, ui: &mut Ui) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let avatar = app.me.ready().and_then(|u| u.avatar.clone());
    if app.signed_in() {
        let pic = Rect::from_center_size(pos2(r.left() + PAD + 18.0, r.center().y), vec2(36.0, 36.0));
        cover(app, ui, pic, avatar.as_deref(), 18.0);
        let name = app.me.ready().map(|u| u.name.clone()).unwrap_or_default();
        let g = one_line(ui, &name, 17.0, text(), r.width() - pic.right() - 80.0);
        let name_r = Rect::from_min_size(pos2(pic.right() + S_M, r.center().y - g.size().y / 2.0), g.size());
        g.put(ui, name_r.min, text());
        // The picture and name open the account's own page.
        let hit = Rect::from_min_max(pic.min - vec2(8.0, 8.0), pos2(name_r.right(), pic.bottom() + 8.0));
        if ui.interact(hit, ui.scope_id().with("home-me"), Sense::click()).clicked() {
            if let Some(me) = app.me.ready().cloned() {
                let ctx = ui.ctx().clone();
                app.open_user(&ctx, me);
            }
        }
    } else {
        ui.painter().text(pos2(r.left() + PAD, r.center().y), Align2::LEFT_CENTER, "SoundPuff", FontId::proportional(24.0), text());
    }
    let hit = Rect::from_center_size(pos2(r.right() - 32.0, r.center().y), vec2(TOUCH, TOUCH));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SETTINGS, hit.center(), 24.0, dim());
    ui.interact(hit, ui.scope_id().with("home-settings"), Sense::click()).clicked()
}

/// The "Your likes" banner: tap to open the likes, the round button plays them shuffled.
fn likes_banner(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.add_space(S_S);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let r = Rect::from_min_max(pos2(row.left() + PAD, row.top()), pos2(row.right() - PAD, row.bottom()));
    let a = accent();
    // Accent fading into the card colour, left to right.
    let mut mesh = egui::Mesh::default();
    let end = rgb(themes::current().menu);
    mesh.colored_vertex(r.left_top(), a.gamma_multiply(0.55));
    mesh.colored_vertex(r.right_top(), end);
    mesh.colored_vertex(r.right_bottom(), end);
    mesh.colored_vertex(r.left_bottom(), a.gamma_multiply(0.55));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::HEART_FILL, pos2(r.left() + 32.0, r.center().y), 28.0, text());
    ui.painter().text(pos2(r.left() + 60.0, r.center().y), Align2::LEFT_CENTER, tl("いいねした曲"), FontId::proportional(18.0), text());
    let disc = Rect::from_center_size(pos2(r.right() - 32.0, r.center().y), vec2(44.0, 44.0));
    ui.painter().circle_filled(disc.center(), 22.0, rgb(themes::current().bg));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SHUFFLE, disc.center(), 22.0, text());
    let shuf = ui.interact(disc, ui.scope_id().with("likes-shuffle"), Sense::click());
    let body = ui.interact(r, ui.scope_id().with("likes-banner"), Sense::click());
    let tracks = app.likes.ready().cloned().unwrap_or_default();
    if shuf.clicked() && tracks.is_empty() && !matches!(app.likes, Load::Loading) {
        // The likes are fetched only now; they play shuffled when they come.
        app.shuffle_likes = true;
        app.load_lib_list(&ctx, 0);
    } else if shuf.clicked() && !tracks.is_empty() {
        let start = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % tracks.len();
        app.play_list(&ctx, tracks, start);
        if !app.snap().shuffle {
            app.toggle_shuffle();
        }
    } else if body.clicked() {
        app.lib_tab = 0;
        app.nav.tab(Screen::Library);
    }
}

/// Recently played, two to a row: cover on the left, title beside it.
fn recent_grid(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let items: Vec<Card> = app.recent.ready().map(|v| v.iter().take(6).cloned().collect()).unwrap_or_default();
    if items.is_empty() {
        return;
    }
    ui.add_space(S_S);
    let w = (ui.available_width() - PAD * 2.0 - S_M) / 2.0;
    for pair in items.chunks(2) {
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
        for (k, c) in pair.iter().enumerate() {
            let r = Rect::from_min_size(pos2(row.left() + PAD + (w + S_M) * k as f32, row.top()), vec2(w, 56.0));
            ui.painter().rect_filled(r, 6.0, rgb(themes::current().menu));
            let pic = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(48.0, 48.0));
            cover(app, ui, pic, c.artwork.as_deref(), if c.round() { 24.0 } else { 4.0 });
            let g = job_line(ui, &[(&c.title, FontId::proportional(13.0), text())], w - 64.0, 2);
            g.put(ui, pos2(pic.right() + S_S, r.center().y - g.size().y / 2.0), text());
            if ui.interact(r, ui.scope_id().with(("recent", c.title.as_str(), k)), Sense::click()).clicked() {
                app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
            }
        }
        ui.add_space(S_S);
    }
}

/// The Feed: a Discover / Following switch at the top; Discover a card at a time, Following
/// as large cards, newest first.
fn feed(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    // The switch: two words, the chosen one on a rounded fill.
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let labels = [tl("ディスカバー"), tl("フォロー中")];
    let font = bold(16.0);
    let ws: Vec<f32> = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), text()).size().x + 36.0).collect();
    let mut x = bar.center().x - (ws[0] + ws[1] + S_S) / 2.0;
    for (k, (l, w)) in labels.iter().zip(&ws).enumerate() {
        let r = Rect::from_min_size(pos2(x, bar.center().y - 20.0), vec2(*w, 40.0));
        let on = app.feed_mode == k;
        if on {
            ui.painter().rect_filled(r, 20.0, rgb(themes::current().menu));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *l, font.clone(), if on { text() } else { dim() });
        if ui.interact(r, ui.scope_id().with(("feed-mode", k)), Sense::click()).clicked() {
            app.feed_mode = k;
        }
        x += w + S_S;
    }
    if !app.signed_in() {
        ui.add_space(S_L);
        ui.vertical_centered(|ui| ui.label(RichText::new(tl("ログインすると、フォロー中の人の新しい曲が表示されます")).color(dim())));
        return;
    }
    if app.feed_mode == 0 {
        if app.discover.idle() {
            app.load_discover(&ctx);
        }
        if status(ui, &app.discover) {
            app.load_discover(&ctx);
        }
        if let Some(tracks) = app.discover.ready().cloned() {
            discover(app, ui, &tracks);
        }
        return;
    }
    if app.feed.idle() {
        app.load_feed(&ctx);
    }
    if status(ui, &app.feed) {
        app.load_feed(&ctx);
    }
    let Some(items) = app.feed.ready().cloned() else { return };
    let tracks: Vec<Track> = items.iter().map(|f| f.track.clone()).collect();
    vscroll(ui.ctx()).id_salt("feed").auto_shrink([false, false]).show(ui, |ui| {
        for (k, f) in items.iter().enumerate() {
            if feed_card(app, ui, f, k) {
                app.play_list(&ctx, tracks.clone(), k);
            }
            ui.add_space(S_L);
        }
    });
}

/// Who posted it (and when) over the song's cover, large, with its title on the picture and a
/// play button. True when the picture was tapped.
fn feed_card(app: &mut App, ui: &mut Ui, f: &FeedItem, k: usize) -> bool {
    let ctx = ui.ctx().clone();
    let w = ui.available_width() - PAD * 2.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0 + w), Sense::hover());
    if !ui.is_rect_visible(r) {
        return false;
    }
    // Header: their picture, name, "reposted" and how long ago; tapping it opens their page.
    let head = Rect::from_min_size(pos2(r.left() + PAD, r.top()), vec2(w, 32.0));
    let pic = Rect::from_min_size(pos2(head.left(), head.center().y - 12.0), vec2(24.0, 24.0));
    cover(app, ui, pic, f.by_avatar.as_deref(), 12.0);
    let what = if f.repost { tl("がリポスト") } else { tl("が投稿") };
    let rest = format!(" {what} · {}", soundpuff_core::ago(&f.at));
    let g = job_line(ui, &[(&f.by, bold(14.0), text()), (&rest, FontId::proportional(13.0), dim())], w - 32.0, 1);
    g.put(ui, pos2(pic.right() + S_S, head.center().y - g.size().y / 2.0), text());
    if ui.interact(head, ui.scope_id().with(("feed-by", k)), Sense::click()).clicked() {
        app.open_user(&ctx, f.by_user.clone());
    }
    let art = Rect::from_min_size(pos2(r.left() + PAD, head.bottom() + S_S), vec2(w, w));
    big_card(app, ui, art, &f.track, ("feed-card", k))
}

/// A song as a large card: its cover filling `r`, darkened toward the bottom where the title,
/// artist and length sit, the like count on the right, a round play button. True when tapped.
fn big_card(app: &mut App, ui: &mut Ui, r: Rect, t: &Track, id: (&str, usize)) -> bool {
    let ctx = ui.ctx().clone();
    // The card's own tap first, so the buttons drawn over it take theirs.
    let body = ui.interact(r, ui.scope_id().with(id), Sense::click());
    cover_fill(app, ui, r, t.artwork.as_deref(), 16.0);
    // Dark at the bottom so the words read on any picture.
    let shade = Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * 0.45), r.max);
    let mut m = egui::Mesh::default();
    let (clear, dark) = (egui::Color32::TRANSPARENT, egui::Color32::from_black_alpha(190));
    m.colored_vertex(shade.left_top(), clear);
    m.colored_vertex(shade.right_top(), clear);
    m.colored_vertex(pos2(shade.right(), shade.bottom() - 16.0), dark);
    m.colored_vertex(pos2(shade.left(), shade.bottom() - 16.0), dark);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(m));
    ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 16.0), r.max), egui::CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 }, dark);
    let white = egui::Color32::WHITE;
    let inner = r.width() - PAD * 2.0 - 64.0;
    let len = format!(" · {}", fmt_len(t.duration_ms));
    let g = job_line(ui, &[(&t.title, bold(20.0), white), (&len, FontId::proportional(13.0), egui::Color32::from_white_alpha(200))], inner, 2);
    let artist_y = r.bottom() - PAD - 20.0;
    g.put(ui, pos2(r.left() + PAD, artist_y - S_S - g.size().y), white);
    let a = one_line(ui, &t.artist, 15.0, egui::Color32::from_white_alpha(220), inner);
    a.put(ui, pos2(r.left() + PAD, artist_y), white);
    // Play, bottom right: a ring with the triangle (or bars while it's this one playing).
    let snap = app.snap();
    let this = snap.track.as_ref().is_some_and(|c| c.id == t.id);
    let c = pos2(r.right() - PAD - 26.0, r.bottom() - PAD - 26.0);
    // Its tap, before the side buttons' so theirs win where they meet.
    let play_hit = ui.interact(Rect::from_center_size(c, vec2(56.0, 56.0)), ui.scope_id().with((id.0, "play", id.1)), Sense::click()).clicked();
    ui.painter().circle_stroke(c, 26.0, egui::Stroke::new(2.0, egui::Color32::from_white_alpha(200)));
    super::player_view::play_glyph(ui, c, 16.0, !this || snap.paused, this && snap.loading, white);
    // Heart, comments and Add down the right side, above the play button; each with a dark
    // disc behind so it reads on any picture.
    let liked = app.liked.contains(&t.id);
    let x = c.x;
    let col_y = r.bottom() - PAD - 52.0 - S_L;
    let rows = [
        (if liked { soundpuff_core::icons::HEART_FILL } else { soundpuff_core::icons::HEART }, soundpuff_core::fmt_count(t.likes), if liked { accent() } else { white }),
        (soundpuff_core::icons::COMMENT, soundpuff_core::fmt_count(t.comments), white),
        (soundpuff_core::icons::ADD, tl("追加").to_string(), white),
    ];
    let mut hit = [false; 3];
    for (k, (icon, label, col)) in rows.into_iter().enumerate() {
        let cy = col_y - (2 - k) as f32 * 72.0 - 28.0;
        let disc = pos2(x, cy + 8.0);
        ui.painter().circle_filled(disc, 30.0, egui::Color32::from_black_alpha(70));
        soundpuff_core::icons::paint(ui.painter(), icon, pos2(x, cy), 26.0, col);
        ui.painter().text(pos2(x, cy + 24.0), Align2::CENTER_CENTER, label, bold(12.0), white);
        hit[k] = ui.interact(Rect::from_center_size(disc, vec2(60.0, 60.0)), ui.scope_id().with((id.0, "side", k, id.1)), Sense::click()).clicked();
    }
    if hit[0] && app.signed_in() {
        app.toggle_like(&ctx, t.id);
        return false;
    }
    if hit[1] {
        app.open_comments(&ctx, std::slice::from_ref(t), 0);
        return false;
    }
    if hit[2] && app.signed_in() {
        app.open_add(&ctx, t.clone());
        return false;
    }
    if this && play_hit {
        app.toggle_pause();
        return false;
    }
    body.clicked() && !this
}

/// Discover: one song's card filling the page; drag up or down for the next or previous.
fn discover(app: &mut App, ui: &mut Ui, tracks: &[Track]) {
    let ctx = ui.ctx().clone();
    if tracks.is_empty() {
        return;
    }
    app.discover_at = app.discover_at.min(tracks.len() - 1);
    let area = ui.available_rect_before_wrap();
    let h = area.height() - S_M;
    let page = |k: isize, off: f32| Rect::from_min_size(pos2(area.left() + PAD, area.top() + off + k as f32 * (h + S_M)), vec2(area.width() - PAD * 2.0, h));
    let drag = ui.interact(area, ui.scope_id().with("discover-drag"), Sense::drag());
    if drag.dragged() {
        app.discover_drag += drag.drag_delta().y;
    }
    if drag.drag_stopped() {
        let at = app.discover_at as isize;
        if app.discover_drag < -80.0 && (app.discover_at + 1) < tracks.len() {
            app.discover_at += 1;
            app.discover_drag += h + S_M;
        } else if app.discover_drag > 80.0 && at > 0 {
            app.discover_at -= 1;
            app.discover_drag -= h + S_M;
        }
    }
    if !drag.dragged() && app.discover_drag != 0.0 {
        // Settle back into place.
        app.discover_drag *= 0.7;
        if app.discover_drag.abs() < 1.0 {
            app.discover_drag = 0.0;
        }
        ctx.request_repaint();
    }
    let off = app.discover_drag;
    let clip = ui.clip_rect().intersect(area);
    let saved = ui.clip_rect();
    ui.set_clip_rect(clip);
    for k in -1isize..=1 {
        let i = app.discover_at as isize + k;
        if i < 0 || i as usize >= tracks.len() {
            continue;
        }
        let r = page(k, off);
        if !r.intersects(clip) {
            continue;
        }
        if big_card(app, ui, r, &tracks[i as usize], ("discover", i as usize)) && k == 0 && off.abs() < 4.0 {
            app.play_list(&ctx, tracks.to_vec(), i as usize);
        }
    }
    ui.set_clip_rect(saved);
}

/// "3:05" from milliseconds.
fn fmt_len(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// The picture at `url` cropped to fill `r` (not stretched).
fn cover_fill(app: &mut App, ui: &Ui, r: Rect, url: Option<&str>, round: f32) {
    let px = r.width().max(r.height()) * ui.ctx().pixels_per_point();
    let tex = url.and_then(|u| app.art.get_sized(u, px).cloned());
    let Some(t) = tex else {
        ui.painter().rect_filled(r, round, faint().gamma_multiply(0.35));
        return;
    };
    let ts = t.size_vec2();
    let (ta, ra) = (ts.x / ts.y, r.width() / r.height());
    let (uw, uh) = if ta > ra { (ra / ta, 1.0) } else { (1.0, ta / ra) };
    let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(uw, uh));
    egui::Image::new(&t).uv(uv).corner_radius(round).paint_at(ui, r);
}

/// Someone's page, laid out as the desktop app's: their header picture (else their photo,
/// blurred) across the top fading into the page, the photo, name and counts centred over it,
/// Play and Shuffle, then the tabs and what the chosen one holds.
fn profile(app: &mut App, ui: &mut Ui, i: usize) {
    let ctx = ui.ctx().clone();
    let Some(p) = app.users.get(i) else { return };
    let u: User = p.user.clone();
    let tab = p.tab;
    let tracks = p.tracks.ready().cloned();
    let lists: Option<Vec<Playlist>> = p.playlists.ready().cloned();
    let people: Option<Vec<Card>> = p.people.ready().cloned();
    let (t_status, l_status, p_status) = (load_kind(&p.tracks), load_kind(&p.playlists), load_kind(&p.people));
    vscroll(ui.ctx()).id_salt(("profile", i)).auto_shrink([false, false]).show(ui, |ui| {
        let full = ui.available_width();
        // As the desktop app: their header picture behind the photo, name and counts. It
        // loads large (see art::max_side), so it stays sharp.
        let photo_y = 112.0;
        let (hero, _) = ui.allocate_exact_size(vec2(full, 330.0), Sense::hover());
        // No header picture (it looked off on a phone): always the photo, dimmer, behind.
        if let Some(t) = u.avatar.as_deref().and_then(|b| app.art.get(b).cloned()) {
            // No header picture: their photo, dimmer, cropped to fill and fading out downward.
            let ts = t.size_vec2();
            let (hw, hh) = (hero.width(), hero.height());
            let (uw, uh) = if ts.x / ts.y > hw / hh { ((hw / hh) / (ts.x / ts.y), 1.0) } else { (1.0, (ts.x / ts.y) / (hw / hh)) };
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(uw, uh));
            let mut m = egui::Mesh::with_texture(t.id());
            for (f, alpha) in [(0.0f32, 0.37f32), (0.45, 0.3), (0.75, 0.13), (1.0, 0.0)] {
                let y = hero.top() + hh * f;
                let v = uv.top() + uv.height() * f;
                let c = egui::Color32::from_white_alpha((alpha * 255.0) as u8);
                m.vertices.push(egui::epaint::Vertex { pos: pos2(hero.left(), y), uv: pos2(uv.left(), v), color: c });
                m.vertices.push(egui::epaint::Vertex { pos: pos2(hero.right(), y), uv: pos2(uv.right(), v), color: c });
            }
            for k in 0..3u32 {
                let j = k * 2;
                m.add_triangle(j, j + 1, j + 2);
                m.add_triangle(j + 1, j + 3, j + 2);
            }
            ui.painter().add(m);
        }
        // Back, over the picture.
        let back = Rect::from_min_size(hero.min, vec2(56.0, 56.0));
        ui.painter().circle_filled(back.center(), 18.0, egui::Color32::from_black_alpha(90));
        soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::BACK, back.center(), 22.0, egui::Color32::WHITE);
        if ui.interact(back, ui.scope_id().with("profile-back"), Sense::click()).clicked() {
            app.nav.back();
        }
        let cx = hero.center().x;
        let photo = Rect::from_center_size(pos2(cx, hero.top() + photo_y), vec2(128.0, 128.0));
        for k in 1..=4 {
            ui.painter().circle_filled(photo.center() + vec2(0.0, 5.0), 64.0 + k as f32 * 3.0, egui::Color32::from_black_alpha(18));
        }
        cover(app, ui, photo, u.avatar.as_deref(), 64.0);
        let name = one_line_font(ui, &u.name, bold(26.0), text(), full - PAD * 2.0);
        name.put(ui, pos2(cx - name.size().x / 2.0, photo.bottom() + 14.0), text());
        // Followers · following · tracks: each opens its tab.
        let parts = [
            (soundpuff_core::i18n::tlf(tl("{} フォロワー"), &[&soundpuff_core::fmt_count(u.followers)]), Tab::Followers),
            (soundpuff_core::i18n::tlf(tl("{} フォロー中"), &[&soundpuff_core::fmt_count(u.followings)]), Tab::Following),
            (soundpuff_core::i18n::tlf(tl("{} トラック"), &[&soundpuff_core::fmt_count(u.tracks)]), Tab::Tracks),
        ];
        let font = FontId::proportional(13.0);
        let dot = "  ·  ";
        let dw = ui.painter().layout_no_wrap(dot.into(), font.clone(), dim()).size().x;
        let ws: Vec<f32> = parts.iter().map(|(t, _)| ui.painter().layout_no_wrap(t.clone(), font.clone(), text()).size().x).collect();
        let mut x = cx - (ws.iter().sum::<f32>() + dw * 2.0) / 2.0;
        let y = photo.bottom() + 62.0;
        let mut pick = None;
        for (k, ((t, tb), w)) in parts.iter().zip(&ws).enumerate() {
            let r = Rect::from_min_size(pos2(x, y - 14.0), vec2(*w, 28.0));
            ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, t, font.clone(), if tab == *tb { accent() } else { dim() });
            if ui.interact(r, ui.scope_id().with(("stat", k)), Sense::click()).clicked() {
                pick = Some(*tb);
            }
            x += w;
            if k < 2 {
                ui.painter().text(pos2(x, y), Align2::LEFT_CENTER, dot, font.clone(), faint());
                x += dw;
            }
        }
        // Play and Shuffle: large, centred.
        let by = photo.bottom() + 104.0;
        let bw = 132.0;
        let play_r = Rect::from_min_size(pos2(cx - bw - S_S / 2.0, by - 22.0), vec2(bw, 44.0));
        let shuf_r = Rect::from_min_size(pos2(cx + S_S / 2.0, by - 22.0), vec2(bw, 44.0));
        // Icon and word centred together in each button.
        let centred = |ui: &mut Ui, r: Rect, word: &'static str, col: egui::Color32| -> f32 {
            let g = ui.painter().layout_no_wrap(tl(word).to_string(), bold(15.0), col);
            let w = 18.0 + 8.0 + g.size().x;
            let x0 = r.center().x - w / 2.0;
            ui.painter().galley(pos2(x0 + 26.0, r.center().y - g.size().y / 2.0), g, col);
            x0 + 9.0
        };
        let bgc = rgb(themes::current().bg);
        ui.painter().rect_filled(play_r, 22.0, text());
        let ix = centred(ui, play_r, "再生", bgc);
        super::player_view::play_glyph(ui, pos2(ix, play_r.center().y), 12.0, true, false, bgc);
        ui.painter().rect_filled(shuf_r, 22.0, rgb(themes::current().menu));
        let ix = centred(ui, shuf_r, "シャッフル", text());
        soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SHUFFLE, pos2(ix, shuf_r.center().y), 18.0, text());
        let all = tracks.clone().unwrap_or_default();
        if ui.interact(play_r, ui.scope_id().with("p-play"), Sense::click()).clicked() && !all.is_empty() {
            app.play_list(&ctx, all.clone(), 0);
            if app.snap().shuffle {
                app.toggle_shuffle();
            }
        }
        if ui.interact(shuf_r, ui.scope_id().with("p-shuf"), Sense::click()).clicked() && !all.is_empty() {
            let start = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) as usize) % all.len();
            app.play_list(&ctx, all.clone(), start);
            if !app.snap().shuffle {
                app.toggle_shuffle();
            }
        }
        // SoundCloud's tabs, as underlined names (as Search and Library); seven don't fit
        // across, so the row scrolls sideways, the line sliding under the picked one.
        let tabs = [(Tab::Top, tl("人気")), (Tab::Tracks, tl("トラック")), (Tab::Reposts, tl("リポスト")), (Tab::Playlists, tl("プレイリスト")), (Tab::Followers, tl("フォロワー")), (Tab::Following, tl("フォロー中")), (Tab::About, tl("概要"))];
        let out = hrow(ui, ("ptabs", i), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(PAD - 12.0);
                let mut line = None;
                for (tb, name) in tabs {
                    let on = tab == tb;
                    let font = if on { bold(15.0) } else { FontId::proportional(15.0) };
                    let g = ui.painter().layout_no_wrap(name.to_string(), font, if on { text() } else { dim() });
                    let (cell, resp) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 44.0), Sense::click());
                    ui.painter().galley(cell.center() - g.size() / 2.0, g, text());
                    if resp.clicked() {
                        pick = Some(tb);
                    }
                    if on {
                        line = Some(cell);
                    }
                }
                ui.add_space(PAD - 12.0);
                if let Some(c) = line {
                    let id = ui.scope_id().with("ptab-line");
                    let x0 = ui.ctx().animate_value_with_time(id.with(0), c.left(), 0.2);
                    let x1 = ui.ctx().animate_value_with_time(id.with(1), c.right(), 0.2);
                    ui.painter().rect_filled(Rect::from_min_max(pos2(x0 + 10.0, c.bottom() - 2.5), pos2(x1 - 10.0, c.bottom())), 1.0, accent());
                }
            });
        });
        let r = out.inner_rect;
        ui.painter().hline(r.x_range(), r.top() + 44.0, egui::Stroke::new(1.0, faint().gamma_multiply(0.4)));
        ui.add_space(S_M);
        if let Some(tb) = pick {
            app.user_tab(&ctx, i, tb);
        }
        match tab {
            Tab::Top | Tab::Tracks | Tab::Reposts => {
                if t_status == 1 {
                    ui.vertical_centered(|ui| ui.spinner());
                } else if t_status == 2 && ui.button(tl("もう一度")).clicked() {
                    app.user_tab(&ctx, i, tab);
                }
                let list = tracks.unwrap_or_default();
                let playing = app.snap().track.map(|t| t.id);
                for (k, t) in list.iter().enumerate() {
                    if track_row(app, ui, t, playing == Some(t.id)) {
                        app.play_list(&ctx, list.clone(), k);
                    }
                }
            }
            Tab::Playlists => {
                if l_status == 1 {
                    ui.vertical_centered(|ui| ui.spinner());
                }
                for pl in lists.unwrap_or_default() {
                    let c = Card { title: pl.title.clone(), sub: soundpuff_core::i18n::tlf(tl("{} 曲"), &[&pl.count]), artwork: pl.artwork.clone(), target: Target::Playlist(pl.id), badge: None };
                    if card_row(app, ui, &c) {
                        app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                    }
                }
            }
            Tab::Followers | Tab::Following => {
                if p_status == 1 {
                    ui.vertical_centered(|ui| ui.spinner());
                }
                for c in people.unwrap_or_default() {
                    if card_row(app, ui, &c) {
                        app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                    }
                }
            }
            Tab::About => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(PAD);
                    ui.set_max_width(full - PAD * 2.0);
                    let bio = if u.bio.is_empty() { tl("自己紹介はありません").to_string() } else { u.bio.clone() };
                    ui.label(RichText::new(bio).size(14.0).color(text()));
                });
            }
        }
        ui.add_space(S_L);
    });
}

/// 0 idle, 1 loading, 2 failed, 3 ready.
fn load_kind<T>(l: &Load<T>) -> u8 {
    match l {
        Load::Idle => 0,
        Load::Loading => 1,
        Load::Failed(_) => 2,
        _ => 3,
    }
}

/// A row for a playlist or a person: picture (round for a person), title and the line under.
fn card_row(app: &mut App, ui: &mut Ui, c: &Card) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let pic = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 6.0), vec2(48.0, 48.0));
    cover(app, ui, pic, c.artwork.as_deref(), if c.round() { 24.0 } else { 6.0 });
    let w = r.right() - pic.right() - PAD - 12.0;
    let g = one_line(ui, &c.title, 15.0, text(), w);
    g.put(ui, pos2(pic.right() + 12.0, r.top() + 10.0), text());
    let g = one_line(ui, &c.sub, 13.0, dim(), w);
    g.put(ui, pos2(pic.right() + 12.0, r.top() + 32.0), dim());
    resp.clicked()
}

/// One line in `font`, cut with "…" to `w`.
fn one_line_font(ui: &Ui, s: &str, font: FontId, col: egui::Color32, w: f32) -> Line {
    job_line(ui, &[(s, font, col)], w, 1)
}

/// Text laid out for drawing, with colour emoji (drawn as pictures over spaces left for them).
pub struct Line {
    galley: std::sync::Arc<egui::Galley>,
    /// (char index, emoji image) and the size they're drawn at.
    spots: Vec<(usize, String, f32)>,
}

impl Line {
    pub fn size(&self) -> egui::Vec2 {
        self.galley.size()
    }

    pub fn put(&self, ui: &Ui, pos: egui::Pos2, col: egui::Color32) {
        let p = ui.painter();
        p.galley(pos, self.galley.clone(), col);
        for (at, file, size) in &self.spots {
            soundpuff_core::emoji::paint_spots(p, pos, &self.galley, &[(*at, file.clone())], *size, col);
        }
    }
}

/// Runs of text in their own fonts and colours, wrapped to `w` in at most `rows` rows
/// (cut with "…"), emoji included.
pub fn job_line(ui: &Ui, parts: &[(&str, FontId, egui::Color32)], w: f32, rows: usize) -> Line {
    let mut job = egui::text::LayoutJob::default();
    let mut spots = Vec::new();
    let mut at = 0;
    for (text, font, col) in parts {
        let (plain, sp) = soundpuff_core::emoji::placeholders(text);
        spots.extend(sp.into_iter().map(|(i, f)| (at + i, f, font.size)));
        at += plain.chars().count();
        job.append(&plain, 0.0, egui::TextFormat::simple(font.clone(), *col));
    }
    job.wrap = egui::text::TextWrapping { max_width: w, max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    Line { galley: ui.painter().layout_job(job), spots }
}

/// The "…" button on a song's row (three dots, 44 pt to tap); opens the song's menu.
fn more_button(app: &mut App, ui: &mut Ui, center: egui::Pos2, salt: impl std::hash::Hash + std::fmt::Debug, t: &Track) -> bool {
    let hit = Rect::from_center_size(center, vec2(TOUCH, TOUCH));
    for dx in [-6.0, 0.0, 6.0] {
        ui.painter().circle_filled(pos2(center.x + dx, center.y), 1.8, dim());
    }
    let clicked = ui.interact(hit, ui.scope_id().with(("more", salt)), Sense::click()).clicked();
    if clicked {
        app.menu_pick = Some(t.clone());
    }
    clicked
}

/// Tabs side by side with a line under the chosen one, which slides when another is picked.
/// The one tapped, if any.
fn underline_tabs(ui: &mut Ui, names: &[&str], cur: usize, salt: &str) -> Option<usize> {
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    // Each tab as wide as its name (and some room), the space left shared out evenly; a long
    // name ("プロフィール") no longer runs into the next. Smaller type if even that won't fit.
    let mut size = 15.0;
    let widths = loop {
        let w: Vec<f32> = names.iter().map(|n| ui.painter().layout_no_wrap(n.to_string(), bold(size), text()).size().x + 20.0).collect();
        if w.iter().sum::<f32>() <= bar.width() || size <= 11.0 {
            break w;
        }
        size -= 1.0;
    };
    let extra = ((bar.width() - widths.iter().sum::<f32>()) / names.len().max(1) as f32).max(0.0);
    let mut picked = None;
    let mut x = bar.left();
    let mut line = (bar.left(), 0.0);
    for (k, n) in names.iter().enumerate() {
        let w = widths[k] + extra;
        let cell = Rect::from_min_size(pos2(x, bar.top()), vec2(w, bar.height()));
        let on = cur == k;
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, *n, if on { bold(size) } else { FontId::proportional(size) }, if on { text() } else { dim() });
        if ui.interact(cell, ui.scope_id().with((salt, k)), Sense::click()).clicked() {
            picked = Some(k);
        }
        if on {
            line = (x, w);
        }
        x += w;
    }
    let lx = ui.ctx().animate_value_with_time(ui.scope_id().with((salt, "line-x")), line.0, 0.2);
    let lw = ui.ctx().animate_value_with_time(ui.scope_id().with((salt, "line-w")), line.1, 0.2);
    ui.painter().hline(bar.x_range(), bar.bottom(), egui::Stroke::new(1.0, faint().gamma_multiply(0.4)));
    ui.painter().rect_filled(Rect::from_min_max(pos2(lx + 10.0, bar.bottom() - 2.5), pos2(lx + lw - 10.0, bar.bottom())), 1.0, accent());
    picked
}

/// A tile: square (round for a person) picture with its title under it. True when tapped.
fn card(app: &mut App, ui: &mut Ui, c: &Card) -> bool {
    let side = CARD;
    let (r, resp) = ui.allocate_exact_size(vec2(side, side + 44.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let pic = Rect::from_min_size(r.min, vec2(side, side));
    let round = if c.round() { side / 2.0 } else { 8.0 };
    cover(app, ui, pic, c.artwork.as_deref(), round);
    if let Some(b) = c.badge {
        // A dark band along the bottom (the picture is only the top track's cover, white ones
        // included), and the label on it: "↗ TRENDING", "◉ STATION".
        // A fade, then a solid strip whose bottom corners follow the card's.
        let (clear, dark) = (egui::Color32::from_black_alpha(0), egui::Color32::from_black_alpha(170));
        let strip = Rect::from_min_max(pos2(pic.left(), pic.bottom() - 24.0), pic.max);
        let fade = Rect::from_min_max(pos2(pic.left(), strip.top() - 18.0), pos2(pic.right(), strip.top()));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(fade.left_top(), clear);
        mesh.colored_vertex(fade.right_top(), clear);
        mesh.colored_vertex(fade.right_bottom(), dark);
        mesh.colored_vertex(fade.left_bottom(), dark);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        let p = ui.painter_at(pic);
        p.add(mesh);
        p.rect_filled(strip, egui::CornerRadius { nw: 0, ne: 0, sw: round as u8, se: round as u8 }, dark);
        let mark = if b == "STATION" { "◉" } else { "↗" };
        p.text(pos2(pic.left() + 8.0, pic.bottom() - 9.0), Align2::LEFT_BOTTOM, format!("{mark} {b}"), bold(11.0), egui::Color32::WHITE);
    }
    let g = job_line(ui, &[(&c.title, bold(14.0), text())], side, 2);
    g.put(ui, pos2(r.left(), pic.bottom() + 4.0), text());
    resp.clicked()
}

/// The picture at `url` in `r`, or a plain square while it loads.
pub fn cover(app: &mut App, ui: &Ui, r: Rect, url: Option<&str>, round: f32) {
    let px = r.width().max(r.height()) * ui.ctx().pixels_per_point();
    let tex = url.and_then(|u| app.art.get_sized(u, px).cloned());
    match tex {
        Some(t) => {
            egui::Image::new(&t).corner_radius(round).paint_at(ui, r);
        }
        None => {
            ui.painter().rect_filled(r, round, faint().gamma_multiply(0.35));
        }
    }
}

/// A song's row: cover, title, artist. True when tapped.
pub fn track_row(app: &mut App, ui: &mut Ui, t: &Track, playing: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, faint().gamma_multiply(0.2));
    }
    let pic = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 6.0), vec2(48.0, 48.0));
    cover(app, ui, pic, t.artwork.as_deref(), 6.0);
    let w = r.right() - pic.right() - PAD - 12.0 - 36.0;
    let col = if playing { accent() } else { text() };
    let more = more_button(app, ui, pos2(r.right() - PAD - 12.0, r.center().y), t.id, t);
    let title = one_line(ui, &t.title, 15.0, col, w);
    title.put(ui, pos2(pic.right() + 12.0, r.top() + 10.0), col);
    let sub = if t.snipped { format!("{} · {}", t.artist, tl("30秒試聴")) } else { t.artist.clone() };
    let sub = one_line(ui, &sub, 13.0, dim(), w);
    sub.put(ui, pos2(pic.right() + 12.0, r.top() + 32.0), dim());
    resp.clicked() && !more
}

pub fn one_line(ui: &Ui, s: &str, size: f32, col: egui::Color32, w: f32) -> Line {
    job_line(ui, &[(s, FontId::proportional(size), col)], w.max(10.0), 1)
}

/// Tracks as rows; a tap plays the list from there.
fn tracks(app: &mut App, ui: &mut Ui, list: &[Track], salt: &str) {
    let ctx = ui.ctx().clone();
    let playing = app.snap().track.map(|t| t.id);
    vscroll(ui.ctx()).id_salt(salt).auto_shrink([false, false]).show_rows(ui, ROW_H, list.len(), |ui, range| {
        for i in range {
            if track_row(app, ui, &list[i], playing == Some(list[i].id)) {
                app.play_list(&ctx, list.to_vec(), i);
            }
        }
    });
}

fn search(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    header(ui, tl("検索"), None);
    // The box. On Android and iOS a real text field lies over it (every keyboard and IME works, no
    // dialog); elsewhere a tap asks for the text.
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    let field = r.shrink2(vec2(PAD, 4.0));
    ui.painter().rect_filled(field, 22.0, rgb(themes::current().menu));
    soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SEARCH, pos2(field.left() + 26.0, field.center().y), 18.0, faint());
    let input = Rect::from_min_max(pos2(field.left() + 46.0, field.top()), pos2(field.right() - 16.0, field.bottom()));
    if cfg!(any(target_os = "android", target_os = "ios")) {
        let ppp = ctx.pixels_per_point();
        let argb = |c: egui::Color32| u32::from_be_bytes([255, c.r(), c.g(), c.b()]);
        platform::search_field(platform::FieldSpec {
            rect: [(input.left() * ppp) as i32, (input.top() * ppp) as i32, (input.width() * ppp) as i32, (input.height() * ppp) as i32],
            text: app.search_q.clone(),
            hint: tl("曲やアーティストを検索").to_string(),
            size_px: 15.0 * ppp,
            color: argb(text()),
            hint_color: argb(faint()),
        });
    } else {
        let (shown, col) = if app.search_q.is_empty() { (tl("曲やアーティストを検索").to_string(), faint()) } else { (app.search_q.clone(), text()) };
        let g = one_line(ui, &shown, 15.0, col, input.width());
        g.put(ui, pos2(input.left(), field.center().y - g.size().y / 2.0), col);
        if resp.clicked() {
            platform::ask_text(tl("検索"), &app.search_q);
        }
    }
    ui.add_space(S_XS);
    if status(ui, &app.search) {
        app.run_search(&ctx);
    }
    let Some(res) = app.search.ready().cloned() else { return };
    // The kinds, as tabs with a line under the chosen one.
    let names = [tl("すべて"), tl("曲"), tl("プロフィール"), tl("プレイリスト"), tl("アルバム")];
    if let Some(k) = underline_tabs(ui, &names, app.search_tab, "stab") {
        app.search_tab = k;
    }
    let nothing = res.tracks.is_empty() && res.users.is_empty() && res.playlists.is_empty() && res.albums.is_empty();
    if nothing {
        ui.add_space(S_L);
        ui.vertical_centered(|ui| ui.label(RichText::new(tl("見つかりませんでした")).color(dim())));
        return;
    }
    let playing = app.snap().track.map(|t| t.id);
    vscroll(ui.ctx()).id_salt(("search", app.search_tab)).auto_shrink([false, false]).show(ui, |ui| {
        match app.search_tab {
            0 => search_all(app, ui, &res, playing),
            1 => {
                for (k, t) in res.tracks.iter().enumerate() {
                    if track_row(app, ui, t, playing == Some(t.id)) {
                        app.play_list(&ctx, res.tracks.clone(), k);
                    }
                }
            }
            2 => {
                for u in &res.users {
                    if card_row(app, ui, &user_card(u)) {
                        app.open_user(&ctx, u.clone());
                    }
                }
            }
            k => {
                for c in if k == 3 { &res.playlists } else { &res.albums } {
                    if card_row(app, ui, c) {
                        app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                    }
                }
            }
        }
        ui.add_space(S_L);
    });
}

fn user_card(u: &User) -> Card {
    Card { title: u.name.clone(), sub: soundpuff_core::i18n::tlf(tl("フォロワー {}"), &[&soundpuff_core::fmt_count(u.followers)]), artwork: u.avatar.clone(), target: Target::User(u.clone()), badge: None }
}

/// The All tab, laid out as the desktop app's: the top result (the best-matching person, else
/// song) as a card with a play button, the first songs, the people as a row of round photos,
/// then playlists, albums and the rest of the songs.
fn search_all(app: &mut App, ui: &mut Ui, res: &soundpuff_core::api::SearchAll, playing: Option<u64>) {
    let ctx = ui.ctx().clone();
    ui.add_space(S_M);
    section_title(ui, tl("トップの結果"));
    ui.add_space(S_S);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 168.0), Sense::hover());
    let card = row.shrink2(vec2(PAD, 0.0));
    let body = ui.interact(card, ui.scope_id().with("top-card"), Sense::click());
    ui.painter().rect_filled(card, 12.0, rgb(themes::current().menu));
    let play_c = pos2(card.right() - 36.0, card.bottom() - 36.0);
    let play = ui.interact(Rect::from_center_size(play_c, vec2(52.0, 52.0)), ui.scope_id().with("top-play"), Sense::click());
    let inner = card.width() - 100.0;
    if let Some(u) = res.users.first() {
        let pic = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(80.0, 80.0));
        cover(app, ui, pic, u.avatar.as_deref(), 40.0);
        let g = one_line_font(ui, &u.name, bold(22.0), text(), inner);
        g.put(ui, pos2(card.left() + 16.0, card.bottom() - 58.0), text());
        let sub = soundpuff_core::i18n::tlf(tl("アーティスト  ·  フォロワー {}"), &[&soundpuff_core::fmt_count(u.followers)]);
        ui.painter().text(pos2(card.left() + 16.0, card.bottom() - 22.0), Align2::LEFT_CENTER, sub, FontId::proportional(13.0), dim());
        if play.clicked() || body.clicked() {
            app.open_user(&ctx, u.clone());
        }
    } else if let Some(t) = res.tracks.first() {
        let pic = Rect::from_min_size(card.min + vec2(16.0, 16.0), vec2(80.0, 80.0));
        cover(app, ui, pic, t.artwork.as_deref(), 6.0);
        let g = one_line_font(ui, &t.title, bold(22.0), text(), inner);
        g.put(ui, pos2(card.left() + 16.0, card.bottom() - 58.0), text());
        let sub = soundpuff_core::i18n::tlf(tl("曲  ·  {}"), &[&t.artist]);
        ui.painter().text(pos2(card.left() + 16.0, card.bottom() - 22.0), Align2::LEFT_CENTER, sub, FontId::proportional(13.0), dim());
        if play.clicked() || body.clicked() {
            app.play_list(&ctx, res.tracks.clone(), 0);
        }
    }
    ui.painter().circle_filled(play_c, 24.0, text());
    super::player_view::play_glyph(ui, play_c, 14.0, true, false, rgb(themes::current().bg));

    if !res.tracks.is_empty() {
        ui.add_space(S_L);
        section_title(ui, tl("曲"));
        ui.add_space(S_S);
        for (k, t) in res.tracks.iter().take(4).enumerate() {
            if track_row(app, ui, t, playing == Some(t.id)) {
                app.play_list(&ctx, res.tracks.clone(), k);
            }
        }
    }
    if !res.users.is_empty() {
        ui.add_space(S_L);
        section_title(ui, tl("アーティスト"));
        ui.add_space(S_M);
        let cards: Vec<Card> = res.users.iter().map(user_card).collect();
        shelf_row(app, ui, &cards, "s-users");
    }
    for (title, list, id) in [(tl("プレイリスト"), &res.playlists, "s-lists"), (tl("アルバム"), &res.albums, "s-albums")] {
        if !list.is_empty() {
            ui.add_space(S_L);
            section_title(ui, title);
            ui.add_space(S_M);
            shelf_row(app, ui, list, id);
        }
    }
    if res.tracks.len() > 4 {
        ui.add_space(S_L);
        section_title(ui, tl("その他の曲"));
        ui.add_space(S_S);
        for (k, t) in res.tracks.iter().enumerate().skip(4) {
            if track_row(app, ui, t, playing == Some(t.id)) {
                app.play_list(&ctx, res.tracks.clone(), k);
            }
        }
    }
}

/// Cards in a sideways-scrolling row; a tap opens the card (a person's page, or a list).
fn shelf_row(app: &mut App, ui: &mut Ui, cards: &[Card], id: &str) {
    let ctx = ui.ctx().clone();
    hrow(ui, id, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            for c in cards {
                if card(app, ui, c) {
                    app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                }
                ui.add_space(S_M);
            }
            ui.add_space(PAD);
        });
    });
}

fn library(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    header(ui, tl("ライブラリ"), None);
    if !app.signed_in() {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tl("ログインすると、いいねやプレイリストが表示されます")).color(dim()));
            ui.add_space(12.0);
            if ui.add(egui::Button::new(RichText::new(tl("SoundCloud にログイン")).size(16.0)).min_size(vec2(220.0, TOUCH))).clicked() {
                platform::start_login();
            }
        });
        return;
    }
    if app.me.idle() {
        app.load_me(&ctx);
    }
    if matches!(app.me, Load::Loading | Load::Failed(_)) {
        if status(ui, &app.me) {
            app.load_me(&ctx);
        }
        return;
    }
    // Likes, Playlists, Following, History: tabs with a line under the chosen one, as Search.
    let tabs = [tl("いいね"), tl("プレイリスト"), tl("フォロー中"), tl("履歴")];
    if let Some(k) = underline_tabs(ui, &tabs, app.lib_tab, "ltab") {
        app.lib_tab = k;
    }
    ui.add_space(6.0);
    match app.lib_tab {
        0 => {
            if app.likes.idle() || status(ui, &app.likes) {
                app.load_lib_list(&ctx, 0);
            }
            if let Some(l) = app.likes.ready().cloned() {
                tracks(app, ui, &l, "likes");
            }
        }
        1 => {
            if app.playlists.idle() || status(ui, &app.playlists) {
                app.load_lib_list(&ctx, 1);
            }
            if let Some(l) = app.playlists.ready().cloned() {
                vscroll(ui.ctx()).id_salt("pls").auto_shrink([false, false]).show(ui, |ui| {
                    for p in &l {
                        let sub = format!("{} {}", p.count, tl("曲"));
                        if row(app, ui, &p.title, &sub, p.artwork.as_deref(), false) {
                            app.open_list(&ctx, p.title.clone(), p.artwork.clone(), Target::Playlist(p.id));
                        }
                    }
                });
            }
        }
        2 => {
            if app.following.idle() || status(ui, &app.following) {
                app.load_lib_list(&ctx, 2);
            }
            if let Some(l) = app.following.ready().cloned() {
                vscroll(ui.ctx()).id_salt("fol").auto_shrink([false, false]).show(ui, |ui| {
                    for c in &l {
                        if row(app, ui, &c.title, &c.sub, c.artwork.as_deref(), true) {
                            app.open_list(&ctx, c.title.clone(), c.artwork.clone(), c.target.clone());
                        }
                    }
                });
            }
        }
        _ => {
            if app.history.idle() || status(ui, &app.history) {
                app.load_lib_list(&ctx, 3);
            }
            if let Some(l) = app.history.ready().cloned() {
                tracks(app, ui, &l, "hist");
            }
        }
    }
}

/// A row for a playlist or a person. True when tapped.
fn row(app: &mut App, ui: &mut Ui, title: &str, sub: &str, art: Option<&str>, round: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H + 4.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let pic = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 6.0), vec2(52.0, 52.0));
    cover(app, ui, pic, art, if round { 26.0 } else { 6.0 });
    let w = r.right() - pic.right() - PAD - 12.0;
    let g = one_line(ui, title, 15.0, text(), w);
    g.put(ui, pos2(pic.right() + 12.0, r.top() + 12.0), text());
    let g = one_line(ui, sub, 13.0, dim(), w);
    g.put(ui, pos2(pic.right() + 12.0, r.top() + 34.0), dim());
    resp.clicked()
}

/// A playlist or a card's tracks, laid out as SoundCloud's own app: the cover, title and
/// "21 tracks · 52:30" centred at the top, Shuffle and a big Play on the right, then the
/// tracks with their plays and length. The top scrolls away with the list.
fn list(app: &mut App, ui: &mut Ui, i: usize) {
    back_header(app, ui, "");
    let Some(page) = app.lists.get(i) else { return };
    if let Load::Failed(_) | Load::Loading = page.tracks {
        status(ui, &page.tracks);
        return;
    }
    let Some(list) = page.tracks.ready().cloned() else { return };
    let title = page.title.clone();
    let art = page.art.clone().or_else(|| list.iter().find_map(|t| t.artwork.clone()));
    let ctx = ui.ctx().clone();
    let playing = app.snap().track.map(|t| t.id);
    vscroll(ui.ctx()).id_salt(("list", i)).auto_shrink([false, false]).show(ui, |ui| {
        let w = ui.available_width();
        // Cover.
        let side = (w * 0.5).min(220.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, side + 8.0), Sense::hover());
        let pic = Rect::from_center_size(pos2(r.center().x, r.top() + side / 2.0), vec2(side, side));
        cover(app, ui, pic, art.as_deref(), 4.0);
        ui.add_space(S_M);
        // Title and what's in it.
        let g = job_line(ui, &[(&title, bold(22.0), text())], w - PAD * 2.0, 2);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
        g.put(ui, pos2(r.center().x - g.size().x / 2.0, r.top()), text());
        ui.add_space(6.0);
        let total: u64 = list.iter().map(|t| t.duration_ms).sum();
        let meta = format!("{} {} · {}", list.len(), tl("曲"), hms(total));
        let g = one_line(ui, &meta, 14.0, dim(), w - PAD * 2.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::hover());
        g.put(ui, pos2(r.center().x - g.size().x / 2.0, r.top()), dim());
        ui.add_space(S_M);
        // Shuffle, and the big Play.
        let (r, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
        let play = Rect::from_center_size(pos2(r.right() - PAD - 28.0, r.center().y), vec2(56.0, 56.0));
        ui.painter().circle_filled(play.center(), 28.0, text());
        let c = play.center();
        let tri = vec![pos2(c.x - 7.0, c.y - 11.0), pos2(c.x - 7.0, c.y + 11.0), pos2(c.x + 12.0, c.y)];
        ui.painter().add(egui::Shape::convex_polygon(tri, rgb(themes::current().bg), egui::Stroke::NONE));
        let shuf = Rect::from_center_size(pos2(play.left() - 40.0, r.center().y), vec2(TOUCH, TOUCH));
        let on = app.snap().shuffle;
        soundpuff_core::icons::paint(ui.painter(), soundpuff_core::icons::SHUFFLE, shuf.center(), 24.0, if on { accent() } else { text() });
        if ui.interact(play, ui.scope_id().with("list-play"), Sense::click()).clicked() && !list.is_empty() {
            let start = if app.snap().shuffle { (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos()) as usize) % list.len() } else { 0 };
            app.play_list(&ctx, list.clone(), start);
        }
        if ui.interact(shuf, ui.scope_id().with("list-shuffle"), Sense::click()).clicked() {
            app.toggle_shuffle();
        }
        ui.add_space(S_M);
        for (k, t) in list.iter().enumerate() {
            if list_row(app, ui, t, playing == Some(t.id)) {
                app.play_list(&ctx, list.clone(), k);
            }
        }
        ui.add_space(S_L);
    });
}

/// "52:30", or "1:02:30" past an hour.
fn hms(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A track in a list page: a bigger cover, the title, who made it, and "▶ 291.2K · 1:55".
fn list_row(app: &mut App, ui: &mut Ui, t: &Track, playing: bool) -> bool {
    const H: f32 = 84.0;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, 0.0, faint().gamma_multiply(0.2));
    }
    let pic = Rect::from_min_size(pos2(r.left() + PAD, r.top() + 6.0), vec2(72.0, 72.0));
    cover(app, ui, pic, t.artwork.as_deref(), 6.0);
    let x = pic.right() + 14.0;
    let w = r.right() - x - PAD - 36.0;
    let col = if playing { accent() } else { text() };
    let more = more_button(app, ui, pos2(r.right() - PAD - 12.0, r.center().y), t.id, t);
    let g = job_line(ui, &[(&t.title, bold(15.0), col)], w, 1);
    g.put(ui, pos2(x, r.top() + 12.0), col);
    let sub = if t.snipped { format!("{} · {}", t.artist, tl("30秒試聴")) } else { t.artist.clone() };
    let g = one_line(ui, &sub, 14.0, dim(), w);
    g.put(ui, pos2(x, r.top() + 34.0), dim());
    // A small play triangle, then the numbers.
    let y = r.top() + 62.0;
    let tri = vec![pos2(x, y - 5.0), pos2(x, y + 5.0), pos2(x + 8.0, y)];
    ui.painter().add(egui::Shape::convex_polygon(tri, dim(), egui::Stroke::NONE));
    let stats = format!("{} · {}", soundpuff_core::fmt_count(t.plays), hms(t.duration_ms));
    let g = one_line(ui, &stats, 13.0, dim(), w - 14.0);
    g.put(ui, pos2(x + 14.0, y - g.size().y / 2.0), dim());
    resp.clicked() && !more
}

fn settings(app: &mut App, ui: &mut Ui) {
    back_header(app, ui, tl("設定"));
    vscroll(ui.ctx()).id_salt("settings").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(8.0);
        section(ui, tl("テーマ"));
        let cur = themes::index();
        for (k, t) in themes::ALL.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TOUCH + 8.0), Sense::click());
            let sw = Rect::from_center_size(pos2(r.left() + PAD + 18.0, r.center().y), vec2(36.0, 36.0));
            ui.painter().rect_filled(sw, 18.0, rgb(t.bg));
            let a = t.accent;
            ui.painter().circle_filled(sw.center(), 8.0, egui::Color32::from_rgb((a >> 16) as u8, (a >> 8) as u8, a as u8));
            ui.painter().text(pos2(sw.right() + 14.0, r.center().y), Align2::LEFT_CENTER, tl(t.name), FontId::proportional(16.0), if k == cur { accent() } else { text() });
            if k == cur {
                ui.painter().circle_filled(pos2(r.right() - PAD - 6.0, r.center().y), 6.0, accent());
            }
            if resp.clicked() {
                themes::set(k);
                super::style::visuals(ui.ctx());
                platform::Settings { theme: k, lang: app.lang }.save();
            }
        }
        ui.add_space(12.0);
        section(ui, tl("クロスフェード"));
        let cur = crate::playback::lock(&app.pb).xfade;
        for (secs, name) in [(0.0, "オフ"), (3.0, "3秒"), (6.0, "6秒"), (10.0, "10秒")] {
            let on = (cur - secs).abs() < 0.01;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TOUCH), Sense::click());
            let label = tl(name);
            ui.painter().text(pos2(r.left() + PAD, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(16.0), if on { accent() } else { text() });
            if on {
                ui.painter().circle_filled(pos2(r.right() - PAD - 6.0, r.center().y), 6.0, accent());
            }
            if resp.clicked() {
                crate::playback::lock(&app.pb).set_xfade(secs);
            }
        }
        ui.add_space(12.0);
        section(ui, tl("言語"));
        for l in [Lang::System, Lang::Ja, Lang::En, Lang::Ko] {
            let on = app.lang == l;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), TOUCH), Sense::click());
            ui.painter().text(pos2(r.left() + PAD, r.center().y), Align2::LEFT_CENTER, l.label(), FontId::proportional(16.0), if on { accent() } else { text() });
            if resp.clicked() {
                app.lang = l;
                soundpuff_core::i18n::set(l);
                platform::Settings { theme: themes::index(), lang: l }.save();
            }
        }
        ui.add_space(12.0);
        section(ui, tl("アカウント"));
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            if app.signed_in() {
                let name = app.me.ready().map(|u| u.name.clone()).unwrap_or_default();
                ui.label(RichText::new(name).color(text()).size(15.0));
                if ui.add(egui::Button::new(tl("ログアウト")).min_size(vec2(0.0, TOUCH))).clicked() {
                    app.sign_out();
                }
            } else if ui.add(egui::Button::new(tl("SoundCloud にログイン")).min_size(vec2(0.0, TOUCH))).clicked() {
                platform::start_login();
            }
        });
        ui.add_space(12.0);
        section(ui, tl("このアプリについて"));
        ui.horizontal(|ui| {
            ui.add_space(PAD);
            ui.label(RichText::new(format!("SoundPuff {}", env!("CARGO_PKG_VERSION"))).color(dim()));
        });
        if let Some(u) = crate::update::newer() {
            ui.horizontal(|ui| {
                ui.add_space(PAD);
                if ui.add(egui::Button::new(format!("{} {}", tl("新しいバージョンがあります:"), u.version)).min_size(vec2(0.0, TOUCH))).clicked() {
                    platform::open_url(&u.apk_url);
                }
            });
        }
        ui.add_space(32.0);
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.add_space(PAD);
        ui.label(RichText::new(title).size(13.0).color(faint()).strong());
    });
    ui.add_space(4.0);
}

/// A page that scrolls up and down. It owns every drag that starts on it (rows included), and
/// lets go of one the first few points show to be sideways, so the row under it can take it.
pub fn vscroll(ctx: &egui::Context) -> egui::ScrollArea {
    use egui::scroll_area::{DragScroll, ScrollSource};
    // Always drag-scrolls: egui's default (OnTouch) waits to have seen a touch, and the scroll
    // area isn't there to catch the first drag after launch, so that one did nothing.
    let drag = if drag_axis(ctx) == Some(false) { DragScroll::Never } else { DragScroll::Always };
    // Room at the end for what floats over the page's bottom (iOS: the tab bar, the mini player).
    #[allow(deprecated)]
    let pad: f32 = ctx.data(|d| d.get_temp(egui::Id::new("bottom-pad"))).unwrap_or(0.0);
    egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).scroll_source(ScrollSource { drag, ..Default::default() }).content_margin(egui::Margin { bottom: pad.clamp(0.0, 127.0) as i8, ..Default::default() })
}

/// A row that scrolls sideways, as on iOS and Android: a drag picks its direction in its first
/// few points; one that starts mostly up or down scrolls the page, a sideways one moves the row
/// (and carries on a little after the finger lifts).
fn hrow<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    hrow_snap(ui, id, None, add)
}

/// `hrow`, and with `page` set it comes to rest on a multiple of it, one page per flick at
/// most, as the official app's paged lists.
fn hrow_snap<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, page: Option<f32>, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
    use egui::scroll_area::{DragScroll, ScrollSource};
    let ctx = ui.ctx().clone();
    #[allow(deprecated)]
    let key = ui.id().with(("hrow", &id));
    let (mut off, mut vel, mut vvel, mut start, mut settle): (f32, f32, f32, f32, Option<f32>) = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let out = egui::ScrollArea::horizontal().id_salt(id).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).scroll_source(ScrollSource { drag: DragScroll::Never, ..Default::default() }).horizontal_scroll_offset(off).show(ui, add);
    let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
    let (down, origin, delta, dt) = ctx.input(|i| (i.pointer.any_down(), i.pointer.press_origin(), i.pointer.delta(), i.stable_dt.clamp(0.001, 0.05)));
    // The row's own band: `inner_rect` runs on to the bottom of the page.
    // and near the page's bottom it can be cut to nothing, so the content's own height.
    let band = Rect::from_min_size(out.inner_rect.min, vec2(out.inner_rect.width(), out.content_size.y));
    let mine = origin.is_some_and(|p| band.contains(p));
    let axis = drag_axis(&ctx);
    if down && mine && axis == Some(false) {
        off -= delta.x;
        vel = 0.6 * vel + 0.4 * (-delta.x / dt);
        settle = None;
    } else if down && mine {
        vel = 0.0;
        start = off;
        settle = None;
    } else if let Some(p) = page {
        // Paged: when the finger lifts, pick the page the flick or the drag points at (one page
        // from where the drag began at most), then glide there.
        if settle.is_none() && (vel != 0.0 || (off / p).fract().abs() > 0.001) {
            let from = (start / p).round();
            let to = ((off + vel * 0.12) / p).round().clamp(from - 1.0, from + 1.0);
            settle = Some((to * p).clamp(0.0, max));
        }
        vel = 0.0;
        if let Some(target) = settle {
            if (target - off).abs() > 0.5 {
                off += (target - off) * (1.0 - (-dt * 14.0).exp());
                ctx.request_repaint();
            } else {
                off = target;
                start = off;
                settle = None;
            }
        }
    } else if vel.abs() > 20.0 {
        off += vel * dt;
        vel *= (-dt * 4.0).exp();
        ctx.request_repaint();
    } else {
        vel = 0.0;
    }
    if off <= 0.0 || off >= max {
        vel = 0.0;
    }
    off = off.clamp(0.0, max);
    // A drag that starts on a card goes to nobody in egui (the card only takes taps), so an
    // up-or-down one is handed to the page here, with the same glide after the finger lifts.
    if down && mine && axis == Some(true) && ctx.dragged_id().is_none() {
        ui.scroll_with_delta(vec2(0.0, delta.y));
        vvel = 0.6 * vvel + 0.4 * (delta.y / dt);
    } else if down {
        vvel = 0.0;
    } else if vvel.abs() > 20.0 {
        ui.scroll_with_delta(vec2(0.0, vvel * dt));
        vvel *= (-dt * 4.0).exp();
        ctx.request_repaint();
    } else {
        vvel = 0.0;
    }
    ctx.data_mut(|d| d.insert_temp(key, (off, vel, vvel, start, settle)));
    out
}

/// Which way the drag going on started: Some(true) up or down, Some(false) sideways, None
/// before it has moved a few points. Kept until the finger lifts.
pub fn drag_axis(ctx: &egui::Context) -> Option<bool> {
    #[allow(deprecated)]
    let id = egui::Id::new("drag-axis");
    let (down, origin, at) = ctx.input(|i| (i.pointer.any_down(), i.pointer.press_origin(), i.pointer.latest_pos()));
    let mut lock: Option<bool> = ctx.data(|d| d.get_temp(id)).flatten();
    if !down {
        lock = None;
    } else if lock.is_none() {
        if let (Some(o), Some(p)) = (origin, at) {
            let d = p - o;
            if d.length() > 6.0 {
                lock = Some(d.y.abs() > d.x.abs());
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, lock));
    lock
}
