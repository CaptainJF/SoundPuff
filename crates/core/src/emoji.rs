//! Colour emoji, Apple's (as on an iPhone): titles are split into runs of text and emoji,
//! and each emoji is drawn as its own 64 px PNG from emoji-datasource-apple, fetched once
//! and kept on disk, where the font would have drawn its monochrome glyph. Emoji Apple's
//! set lacks come from Twemoji instead.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use egui::{Align, Align2, Color32, FontId, Painter, Pos2, Rect, TextureHandle, pos2, vec2};

const CDN: &str = "https://cdn.jsdelivr.net/npm/emoji-datasource-apple@15.1.2/img/apple/64";
/// Google's (as Android draws them), for the phone app.
const CDN_GOOGLE: &str = "https://cdn.jsdelivr.net/npm/emoji-datasource-google@15.1.2/img/google/64";
/// For the few emoji Apple's set lacks (or a fetch that fails): Twitter's.
const TWEMOJI: &str = "https://cdn.jsdelivr.net/gh/jdecked/twemoji@latest/assets/72x72";

/// Twemoji names its files without U+FE0F, except in ZWJ sequences.
fn twemoji_name(file: &str) -> String {
    if file.contains("200d") { file.to_string() } else { file.split('-').filter(|c| *c != "fe0f").collect::<Vec<_>>().join("-") }
}

struct Set {
    /// Code points joined by '-', lower-case hex → the image's name.
    files: HashMap<String, String>,
    longest: usize,
    /// Loaded images; `None` while one is being fetched (or if it failed).
    tex: Mutex<HashMap<String, Option<TextureHandle>>>,
    http: reqwest::blocking::Client,
    cdn: &'static str,
}

static SET: OnceLock<Set> = OnceLock::new();

pub fn load(http: reqwest::blocking::Client) {
    load_from(http, CDN);
}

/// As `load`, with Google's emoji (Android's own look) in place of Apple's.
pub fn load_google(http: reqwest::blocking::Client) {
    load_from(http, CDN_GOOGLE);
}

fn load_from(http: reqwest::blocking::Client, cdn: &'static str) {
    let mut files = HashMap::new();
    let mut longest = 1;
    for line in include_str!("../../../assets/emoji_map.txt").lines() {
        if let Some((k, f)) = line.split_once(' ') {
            longest = longest.max(k.split('-').count());
            files.insert(k.to_string(), f.to_string());
        }
    }
    let _ = SET.set(Set { files, longest, tex: Mutex::new(HashMap::new()), http, cdn });
}

fn cache_dir() -> PathBuf {
    crate::cache_root().join("emoji")
}

/// The image for one emoji, fetching it (disk cache, then the CDN) the first time.
fn texture(ctx: &egui::Context, set: &'static Set, file: &str) -> Option<TextureHandle> {
    let mut map = set.tex.lock().unwrap();
    if let Some(t) = map.get(file) {
        return t.clone();
    }
    map.insert(file.to_string(), None);
    let (file, ctx) = (file.to_string(), ctx.clone());
    std::thread::spawn(move || {
        // Each set in its own folder, so the desktop's Apple images aren't shown as Google's.
        let dir = if set.cdn == CDN { cache_dir() } else { cache_dir().join("google") };
        let path = dir.join(format!("{file}.png"));
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => {
                let get = |url: String| set.http.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).ok();
                let Some(b) = get(format!("{}/{file}.png", set.cdn)).or_else(|| get(format!("{TWEMOJI}/{}.png", twemoji_name(&file)))) else { return };
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(&path, &b);
                b.to_vec()
            }
        };
        let Ok(img) = image::load_from_memory(&bytes) else { return };
        let img = img.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let t = ctx.load_texture(format!("emoji:{file}"), ci, egui::TextureOptions::LINEAR);
        set.tex.lock().unwrap().insert(file, Some(t));
        ctx.request_repaint();
    });
    None
}

enum Run {
    Text(String),
    Emoji(String),
}

fn key(chars: &[char]) -> String {
    chars.iter().map(|c| format!("{:04x}", *c as u32)).collect::<Vec<_>>().join("-")
}

/// Text and emoji, longest emoji sequence first (flags, families, skin tones, ❤️‍🔥).
fn runs(text: &str, set: &Set) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    while i < chars.len() {
        // Nothing below U+00A9 is an emoji on its own: skip the lookups.
        let found = if (chars[i] as u32) < 0xa9 {
            None
        } else {
            (1..=set.longest.min(chars.len() - i)).rev().find_map(|n| set.files.get(&key(&chars[i..i + n])).map(|f| (n, f.clone())))
        };
        match found {
            Some((n, file)) => {
                if !plain.is_empty() {
                    out.push(Run::Text(std::mem::take(&mut plain)));
                }
                out.push(Run::Emoji(file));
                i += n;
                while i < chars.len() && chars[i] == '\u{fe0f}' {
                    i += 1;
                }
            }
            None => {
                if chars[i] != '\u{fe0f}' {
                    plain.push(chars[i]);
                }
                i += 1;
            }
        }
    }
    if !plain.is_empty() {
        out.push(Run::Text(plain));
    }
    out
}

/// Like `Painter::text`, with Apple's emoji in colour. Returns the rect drawn.
pub fn text(p: &Painter, pos: Pos2, anchor: Align2, text: impl ToString, font: FontId, color: Color32) -> Rect {
    let text = text.to_string();
    let Some(set) = SET.get() else { return p.text(pos, anchor, text, font, color) };
    let runs = runs(&text, set);
    if !runs.iter().any(|r| matches!(r, Run::Emoji(_))) {
        return p.text(pos, anchor, text, font, color);
    }
    let em = font.size * 1.18;
    let galleys: Vec<_> = runs
        .iter()
        .map(|r| match r {
            Run::Text(t) => Some(p.layout_no_wrap(t.clone(), font.clone(), color)),
            Run::Emoji(_) => None,
        })
        .collect();
    let row_h = galleys.iter().flatten().map(|g| g.size().y).fold(p.fonts_mut(|f| f.row_height(&font)), f32::max);
    let width: f32 = galleys.iter().map(|g| g.as_ref().map_or(em + 2.0, |g| g.size().x)).sum();
    let x0 = match anchor.x() {
        Align::Min => pos.x,
        Align::Center => pos.x - width / 2.0,
        Align::Max => pos.x - width,
    };
    let y0 = match anchor.y() {
        Align::Min => pos.y,
        Align::Center => pos.y - row_h / 2.0,
        Align::Max => pos.y - row_h,
    };
    let mut x = x0;
    for (r, g) in runs.iter().zip(galleys) {
        match (r, g) {
            (_, Some(g)) => {
                let w = g.size().x;
                p.galley(pos2(x, y0 + (row_h - g.size().y) / 2.0), g, color);
                x += w;
            }
            (Run::Emoji(file), None) => {
                if let Some(t) = texture(p.ctx(), set, file) {
                    let r = Rect::from_center_size(pos2(x + 1.0 + em / 2.0, y0 + row_h / 2.0), vec2(em, em));
                    // Faded along with the text (dim rows, pages fading in), never tinted.
                    p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(color.a()));
                }
                x += em + 2.0;
            }
            _ => {}
        }
    }
    Rect::from_min_size(pos2(x0, y0), vec2(width, row_h))
}

/// A wrapped paragraph (a description, a comment) with Apple's emoji in colour: laid out
/// with an em space where each emoji goes, which is then drawn over.
pub fn wrapped(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, width: f32) -> egui::Response {
    let set = SET.get();
    let mut plain = String::new();
    let mut spots = Vec::new();
    let runs = match set {
        Some(set) => runs(text, set),
        None => vec![Run::Text(text.to_string())],
    };
    for r in runs {
        match r {
            Run::Text(t) => plain.push_str(&t),
            Run::Emoji(f) => {
                spots.push((plain.chars().count(), f));
                plain.push('\u{2003}');
            }
        }
    }
    let galley = ui.painter().layout(plain, font.clone(), color, width);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    let p = ui.painter();
    p.galley(rect.min, galley.clone(), color);
    if let Some(set) = set {
        let em = font.size * 1.15;
        for (at, file) in spots {
            let Some(t) = texture(p.ctx(), set, &file) else { continue };
            let c = galley.pos_from_cursor(egui::text::CCursor::new(at));
            let r = Rect::from_center_size(rect.min + vec2(c.left() + font.size / 2.0, c.center().y), vec2(em, em));
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(color.a()));
        }
    }
    resp
}

/// `text` with an em space where each emoji goes, and (char index, image) for each: lay the
/// text out as usual, then `paint_spots` draws the emoji over their spaces.
pub fn placeholders(text: &str) -> (String, Vec<(usize, String)>) {
    let Some(set) = SET.get() else { return (text.to_string(), Vec::new()) };
    let mut plain = String::new();
    let mut spots = Vec::new();
    for r in runs(text, set) {
        match r {
            Run::Text(t) => plain.push_str(&t),
            Run::Emoji(f) => {
                spots.push((plain.chars().count(), f));
                plain.push('\u{2003}');
            }
        }
    }
    (plain, spots)
}

/// Draws `spots` (from `placeholders`) over `galley`, laid out at `origin` in a font of `size`.
/// Spots cut off by an ellipsis aren't drawn.
pub fn paint_spots(p: &Painter, origin: Pos2, galley: &egui::Galley, spots: &[(usize, String)], size: f32, color: Color32) {
    let Some(set) = SET.get() else { return };
    let chars: Vec<char> = galley.text().chars().collect();
    let em = size * 1.15;
    for (at, file) in spots {
        if chars.get(*at) != Some(&'\u{2003}') {
            continue;
        }
        let Some(t) = texture(p.ctx(), set, file) else { continue };
        let c = galley.pos_from_cursor(egui::text::CCursor::new(*at));
        let r = Rect::from_center_size(origin + vec2(c.left() + size / 2.0, c.center().y), vec2(em, em));
        p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(color.a()));
    }
}

/// How wide `text` draws (with emoji), for laying it out before painting.
pub fn width(p: &Painter, text: &str, font: FontId) -> f32 {
    let far = Painter::new(p.ctx().clone(), p.layer_id(), Rect::NOTHING);
    text_measure(&far, text, font)
}

fn text_measure(p: &Painter, text: &str, font: FontId) -> f32 {
    self::text(p, pos2(-10000.0, -10000.0), Align2::LEFT_TOP, text, font, Color32::TRANSPARENT).width()
}

/// The links in `text`: (start, end) char ranges of http(s)://… and www.… runs, with
/// the URL to open; trailing punctuation left out.
pub fn find_links(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
        let starts = (rest.starts_with("http://") || rest.starts_with("https://") || rest.starts_with("www.")) && (i == 0 || !chars[i - 1].is_alphanumeric());
        // @name: a SoundCloud user (not an e-mail address, where a letter comes before).
        let handle = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        if !starts && chars[i] == '@' && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '.' || chars[i - 1] == '_')) {
            let mut j = i + 1;
            while j < chars.len() && handle(chars[j]) {
                j += 1;
            }
            while j > i + 1 && chars[j - 1] == '-' {
                j -= 1;
            }
            if j > i + 1 {
                let name: String = chars[i + 1..j].iter().collect();
                out.push((i, j, format!("https://soundcloud.com/{name}")));
                i = j;
                continue;
            }
        }
        if !starts {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < chars.len() && !chars[j].is_whitespace() && !"<>\"'「」（）【】、。\u{2003}".contains(chars[j]) {
            j += 1;
        }
        while j > i && ".,;:!?)]}".contains(chars[j - 1]) {
            j -= 1;
        }
        let s: String = chars[i..j].iter().collect();
        let url = if s.starts_with("www.") { format!("https://{s}") } else { s };
        out.push((i, j, url));
        i = j.max(i + 1);
    }
    out
}

/// `wrapped`, with its links blue and clickable: the link clicked, if one was.
pub fn linked(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, width: f32) -> Option<String> {
    let set = SET.get();
    let mut plain = String::new();
    let mut spots = Vec::new();
    let runs = match set {
        Some(set) => runs(text, set),
        None => vec![Run::Text(text.to_string())],
    };
    for r in runs {
        match r {
            Run::Text(t) => plain.push_str(&t),
            Run::Emoji(f) => {
                spots.push((plain.chars().count(), f));
                plain.push('\u{2003}');
            }
        }
    }
    let links = find_links(&plain);
    let blue = Color32::from_rgb(110, 160, 255);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let byte = |c: usize| plain.char_indices().nth(c).map_or(plain.len(), |(b, _)| b);
    let mut at = 0;
    let plain_fmt = egui::TextFormat { font_id: font.clone(), color, ..Default::default() };
    let link_fmt = egui::TextFormat { font_id: font.clone(), color: blue, underline: egui::Stroke::new(1.0, blue.gamma_multiply(0.6)), ..Default::default() };
    for (a, b, _) in &links {
        job.append(&plain[byte(at)..byte(*a)], 0.0, plain_fmt.clone());
        job.append(&plain[byte(*a)..byte(*b)], 0.0, link_fmt.clone());
        at = *b;
    }
    job.append(&plain[byte(at)..], 0.0, plain_fmt);
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), egui::Sense::click());
    let p = ui.painter();
    p.galley(rect.min, galley.clone(), color);
    if let Some(set) = set {
        let em = font.size * 1.15;
        for (at, file) in spots {
            let Some(t) = texture(p.ctx(), set, &file) else { continue };
            let c = galley.pos_from_cursor(egui::text::CCursor::new(at));
            let r = Rect::from_center_size(rect.min + vec2(c.left() + font.size / 2.0, c.center().y), vec2(em, em));
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(color.a()));
        }
    }
    let over = |pos: Pos2| -> Option<String> {
        let local = pos - rect.min;
        // Only on the text itself, not past a line's end.
        let row = galley.rows.iter().find(|r| local.y >= r.min_y() && local.y < r.max_y())?;
        if local.x > row.rect().right() {
            return None;
        }
        let c = galley.cursor_from_pos(local).index.0;
        links.iter().find(|(a, b, _)| c >= *a && c < *b).map(|l| l.2.clone())
    };
    if let Some(url) = resp.hover_pos().and_then(over) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let _ = resp.clone().on_hover_text(url);
    }
    if resp.clicked() { resp.interact_pointer_pos().and_then(over) } else { None }
}

#[cfg(test)]
mod tests {
    use super::find_links;

    #[test]
    fn links_are_found_without_trailing_punctuation() {
        let l = find_links("見て→https://soundcloud.com/abc/song. と www.example.com/x)、終わり");
        assert_eq!(l.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), ["https://soundcloud.com/abc/song", "https://www.example.com/x"]);
        assert!(find_links("no links here, nothttp://x").is_empty());
    }
}

#[cfg(test)]
mod mention_tests {
    use super::*;

    #[test]
    fn mentions_link_to_soundcloud() {
        let l = find_links("feat @Lazy_Doll- and mail a@b.com, see https://x.com");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].2, "https://soundcloud.com/Lazy_Doll");
        assert_eq!(l[1].2, "https://x.com");
    }
}

/// The links and @mentions in `text`, as (byte range, what it points to).
pub fn links(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"(?:https?://|(?:www\.)?soundcloud\.com/)[^\s<>()\[\]{}「」『』、。]+|(?:^|[^\w@.])(@[A-Za-z0-9_-]{2,})").unwrap());
    let mut out = Vec::new();
    for c in re.captures_iter(text) {
        // A mention's match may start with the character before the @.
        let m = c.get(1).unwrap_or_else(|| c.get(0).unwrap());
        let mut end = m.end();
        // Not the sentence's punctuation after a link.
        while end > m.start() && text[..end].ends_with(['.', ',', '!', '?', ':', ';', '\'', '"']) {
            end -= 1;
        }
        out.push((m.start()..end, text[m.start()..end].to_string()));
    }
    out
}

/// `wrapped`, with the links and @mentions in `link` colour; gives back the one tapped.
pub fn wrapped_links(ui: &mut egui::Ui, text: &str, font: FontId, color: Color32, link: Color32, width: f32) -> Option<String> {
    let found = links(text);
    if found.is_empty() {
        wrapped(ui, text, font, color, width);
        return None;
    }
    let set = SET.get();
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let mut spots = Vec::new();
    // (start, end) in characters of the laid-out text, per link.
    let mut ranges = Vec::new();
    let mut chars = 0usize;
    let mut push = |job: &mut egui::text::LayoutJob, piece: &str, col: Color32, chars: &mut usize, spots: &mut Vec<(usize, String)>| {
        let rs = match set {
            Some(set) => runs(piece, set),
            None => vec![Run::Text(piece.to_string())],
        };
        for r in rs {
            let t = match r {
                Run::Text(t) => t,
                Run::Emoji(f) => {
                    spots.push((*chars, f));
                    "\u{2003}".to_string()
                }
            };
            *chars += t.chars().count();
            job.append(&t, 0.0, egui::TextFormat { font_id: font.clone(), color: col, ..Default::default() });
        }
    };
    let mut at = 0;
    for (r, target) in &found {
        push(&mut job, &text[at..r.start], color, &mut chars, &mut spots);
        let from = chars;
        push(&mut job, &text[r.clone()], link, &mut chars, &mut spots);
        ranges.push((from, chars, target.clone()));
        at = r.end;
    }
    push(&mut job, &text[at..], color, &mut chars, &mut spots);
    let galley = ui.painter().layout_job(job);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), egui::Sense::click());
    let p = ui.painter();
    p.galley(rect.min, galley.clone(), color);
    if let Some(set) = set {
        let em = font.size * 1.15;
        for (at, file) in spots {
            let Some(t) = texture(p.ctx(), set, &file) else { continue };
            let c = galley.pos_from_cursor(egui::text::CCursor::new(at));
            let r = Rect::from_center_size(rect.min + vec2(c.left() + font.size / 2.0, c.center().y), vec2(em, em));
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(color.a()));
        }
    }
    if resp.clicked() {
        let pos = resp.interact_pointer_pos()? - rect.min;
        let k = galley.cursor_from_pos(pos).index.0;
        return ranges.into_iter().find(|(a, b, _)| k >= *a && k < *b).map(|(_, _, t)| t);
    }
    None
}

#[cfg(test)]
mod link_tests {
    #[test]
    fn finds_links_and_mentions() {
        let l: Vec<String> = super::links("prod @daisy_beats. https://soundcloud.com/x/y, mail a@b.c").into_iter().map(|(_, t)| t).collect();
        assert_eq!(l, vec!["@daisy_beats", "https://soundcloud.com/x/y"]);
    }
}
