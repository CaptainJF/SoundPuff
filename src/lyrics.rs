//! Lyrics from open, keyless sources, looked up by artist, title and length (SoundCloud
//! has none of its own):
//! - Unison (unison.betterlyrics.org), the community lyrics service: often timed word by
//!   word (TTML), sometimes by line (LRC) or not at all.
//! - LRCLIB (lrclib.net): timed by line (LRC), or plain text.
//!
//! Every source that has the song is kept so the listener can switch. A sped up / slowed
//! upload with nothing of its own borrows the original's timed lyrics, stretched to fit.

use anyhow::Result;
use serde_json::Value;

const LRCLIB: &str = "https://lrclib.net/api";
const UNISON: &str = "https://unison.betterlyrics.org/lyrics";
/// Both services ask apps to say who they are.
const AGENT: &str = concat!("SoundPuff/", env!("CARGO_PKG_VERSION"), " (https://github.com/CaptainJF/SoundPuff)");
/// A pause this long between sung lines gets a "♪" line of its own.
const BREAK: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Unison,
    Lrclib,
    /// The original song's LRCLIB lyrics, stretched to a sped up / slowed edit.
    Original,
    /// Added in SoundPuff by the song's uploader (our own lyrics site).
    Puff,
}

/// SoundPuff's own lyrics site (a Cloudflare Worker): uploaders add lyrics to their songs.
pub const PUFF: &str = "https://soundpuff-lyrics.yokai-model-viewer.workers.dev";

/// The uploader's own lyrics for a track, from SoundPuff's site.
fn puff(http: &reqwest::blocking::Client, id: u64, song: f64) -> Result<Option<Lyrics>> {
    let Some(v) = get(http, reqwest::Url::parse(&format!("{PUFF}/api/lyrics/{id}"))?)? else { return Ok(None) };
    let lines = v["synced"].as_str().map(parse_lrc).unwrap_or_default();
    let mut l = make(Source::Puff, lines, v["plain"].as_str().unwrap_or(""), song, Some((if v["proxy"].as_i64() == Some(1) { "proxy".into() } else { String::new() }, format!("https://captainjf.github.io/SoundPuff/lyrics/?id={id}"))));
    if let Some(l) = &mut l {
        l.raw = v["synced"].as_str().map(String::from);
    }
    Ok(l)
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Unison => "Unison",
            Source::Lrclib => "LRCLIB",
            Source::Original => "LRCLIB*",
            Source::Puff => "SoundPuff",
        }
    }
}

/// A timed piece of a line: a word or a syllable. `text` keeps its trailing space.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// Empty for lines timed as a whole.
    pub words: Vec<Word>,
    /// A pause in the singing (drawn as dots).
    pub gap: bool,
}

#[derive(Clone, Debug)]
pub struct Lyrics {
    pub source: Source,
    /// Empty when only plain text was found.
    pub lines: Vec<Line>,
    pub plain: String,
    /// Some line is timed word by word.
    pub word_synced: bool,
    /// Unison's credit: who submitted the lyrics, and the page to link.
    pub credit: Option<(String, String)>,
    /// The LRC as it was stored (SoundPuff's own), for editing it again.
    pub raw: Option<String>,
}

impl Lyrics {
    pub fn synced(&self) -> bool {
        !self.lines.is_empty()
    }
    /// What the source tab says: "Unison · 単語" and the like.
    pub fn kind(&self) -> &'static str {
        if self.word_synced {
            "word"
        } else if self.synced() {
            "line"
        } else {
            "plain"
        }
    }
    /// The words to copy: a line each, no times, no pauses.
    pub fn copy_text(&self) -> String {
        if self.lines.is_empty() {
            return self.plain.clone();
        }
        self.lines.iter().filter(|l| !l.gap).map(|l| l.text.trim()).collect::<Vec<_>>().join("\n")
    }
}

/// The title and artist to look up, from a SoundCloud upload. Uploads are often
/// "Artist - Title (prod. X) [Free]", by an account whose name isn't the artist's.
pub fn query(uploader: &str, title: &str) -> (String, String) {
    let mut artist = uploader.trim().to_string();
    let mut name = title.trim().to_string();
    for sep in [" - ", " – ", " — ", " ｜ ", " | "] {
        if let Some((a, t)) = name.split_once(sep) {
            if !a.trim().is_empty() && !t.trim().is_empty() {
                artist = a.trim().to_string();
                name = t.trim().to_string();
                break;
            }
        }
    }
    (strip_artist(&artist), strip_title(&name))
}

/// Words marking a speed edit.
const EDITS: [&str; 6] = ["sped up", "speed up", "slowed", "nightcore", "reverb", "daycore"];

/// Whether an upload is a sped up / slowed edit of a song.
pub fn is_edit(title: &str) -> bool {
    let l = title.to_lowercase();
    EDITS.iter().any(|k| l.contains(k))
}

/// Brackets (producers, features, "free download", "sped up") go; so does a trailing
/// "feat. …" / "prod. …", and a bare "sped up" / "slowed + reverb".
fn strip_title(t: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in t.chars() {
        match ch {
            '(' | '[' | '{' | '（' | '【' => depth += 1,
            ')' | ']' | '}' | '）' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let lower = out.to_lowercase();
    let mut keys = vec![" feat.", " feat ", " ft.", " ft ", " prod.", " prod ", " w/ "];
    let edits: Vec<String> = EDITS.iter().map(|e| format!(" {e}")).collect();
    keys.extend(edits.iter().map(String::as_str));
    let cut = keys.iter().filter_map(|k| lower.find(k)).min().unwrap_or(out.len());
    let cut = if out.is_char_boundary(cut) { cut } else { out.len() };
    out[..cut].split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_artist(a: &str) -> String {
    let lower = a.to_lowercase();
    let cut = [" feat.", " ft.", " x ", " & ", ", "].iter().filter_map(|k| lower.find(k)).min().unwrap_or(a.len());
    let cut = if a.is_char_boundary(cut) { cut } else { a.len() };
    a[..cut].trim().to_string()
}

/// "1:02.5", "01:02:03.25", "62.5s" or "62.5" → seconds.
fn secs(t: &str) -> Option<f64> {
    let t = t.trim();
    if let Some(s) = t.strip_suffix('s') {
        return s.parse().ok();
    }
    let mut total = 0.0;
    for part in t.split(':') {
        total = total * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(total)
}

/// LRC lines, "[01:23.45] words", also with "<01:23.80>" stamps before each word
/// (enhanced LRC). A line may carry several line stamps.
pub fn parse_lrc(lrc: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in lrc.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(body) = rest.strip_prefix('[') {
            let Some(end) = body.find(']') else { break };
            let tag = &body[..end];
            rest = &body[end + 1..];
            if let Some(t) = tag.contains(':').then(|| secs(tag)).flatten() {
                stamps.push(t);
            }
        }
        // word stamps
        let mut words: Vec<Word> = Vec::new();
        if rest.contains('<') {
            let mut s = rest;
            while let Some(i) = s.find('<') {
                let Some(j) = s[i..].find('>') else { break };
                if let (Some(w), Some(t)) = (words.last_mut(), Some(&s[..i])) {
                    w.text.push_str(t);
                }
                let at = secs(&s[i + 1..i + j]);
                s = &s[i + j + 1..];
                if let Some(at) = at {
                    if let Some(w) = words.last_mut() {
                        w.end = at;
                    }
                    words.push(Word { start: at, end: at, text: String::new() });
                }
            }
            if let Some(w) = words.last_mut() {
                w.text.push_str(s);
            }
            words.retain(|w| !w.text.trim().is_empty());
        }
        let rest = if rest.trim().chars().all(|c| c.is_whitespace() || "♪♫♬♩".contains(c)) { "" } else { rest };
        let text = if words.is_empty() { rest.trim().to_string() } else { words.iter().map(|w| w.text.as_str()).collect::<String>().trim().to_string() };
        for t in stamps {
            out.push(Line { start: t, end: -1.0, text: text.clone(), words: words.clone(), gap: false });
        }
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let k = format!(" {name}=\"");
    let i = tag.find(&k)? + k.len();
    let j = tag[i..].find('"')?;
    Some(tag[i..i + j].to_string())
}

/// TTML (Apple-style): a `<p>` a line, `<span begin end>` a word. Words with no space
/// between them are syllables of one word. Background vocals (`ttm:role="x-bg"`) are
/// shown in brackets.
pub fn parse_ttml(x: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut rest = x;
    while let Some(i) = rest.find("<p ") {
        let after = &rest[i..];
        let Some(close) = after.find("</p>") else { break };
        let p = &after[..close];
        rest = &after[close + 4..];
        let head_end = p.find('>').unwrap_or(p.len());
        let head = &p[..head_end];
        let (Some(b), e) = (attr(head, "begin").and_then(|v| secs(&v)), attr(head, "end").and_then(|v| secs(&v))) else { continue };
        let body = &p[(head_end + 1).min(p.len())..];
        // walk the tags: a span with a begin opens a word; text goes to the open word, or
        // (between words) a space marks a word break.
        let mut words: Vec<Word> = Vec::new();
        let mut bg_depth: Vec<bool> = Vec::new();
        let mut in_bg = 0usize;
        let mut cur: Option<usize> = None;
        let mut s = body;
        while !s.is_empty() {
            if let Some(tag_body) = s.strip_prefix('<') {
                let end = tag_body.find('>').unwrap_or(tag_body.len());
                let tag = &tag_body[..end];
                s = &tag_body[(end + 1).min(tag_body.len())..];
                if tag.starts_with("/span") {
                    if bg_depth.pop() == Some(true) {
                        in_bg -= 1;
                        if let Some(w) = words.last_mut() {
                            w.text = format!("{})", w.text.trim_end());
                        }
                    }
                    cur = None;
                } else if tag.starts_with("span") {
                    let tag = format!(" {tag}");
                    let bg = attr(&tag, "ttm:role").is_some_and(|r| r == "x-bg");
                    bg_depth.push(bg);
                    if bg {
                        in_bg += 1;
                        if let Some(w) = words.last_mut() {
                            if !w.text.ends_with(' ') {
                                w.text.push(' ');
                            }
                        }
                        words.push(Word { start: f64::NAN, end: f64::NAN, text: "(".into() });
                        cur = None;
                    } else if let (Some(sb), Some(se)) = (attr(&tag, "begin").and_then(|v| secs(&v)), attr(&tag, "end").and_then(|v| secs(&v))) {
                        // the "(" placeholder takes the first background word's time
                        if let Some(w) = words.last_mut().filter(|w| w.start.is_nan()) {
                            w.start = sb;
                            w.end = se;
                            cur = Some(words.len() - 1);
                        } else {
                            words.push(Word { start: sb, end: se, text: String::new() });
                            cur = Some(words.len() - 1);
                        }
                    }
                }
                let _ = in_bg;
            } else {
                let end = s.find('<').unwrap_or(s.len());
                let t = unescape(&s[..end]);
                s = &s[end..];
                match cur {
                    Some(k) => words[k].text.push_str(&t),
                    None => {
                        if t.chars().any(char::is_whitespace) {
                            if let Some(w) = words.last_mut() {
                                if !w.text.ends_with(' ') {
                                    w.text.push(' ');
                                }
                            }
                        }
                    }
                }
            }
        }
        words.retain(|w| !w.start.is_nan() && !w.text.trim().is_empty());
        let text = words.iter().map(|w| w.text.as_str()).collect::<String>().trim().to_string();
        if text.is_empty() {
            continue;
        }
        out.push(Line { start: b, end: e.unwrap_or(-1.0), text, words, gap: false });
    }
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// Ends filled in (a line runs to the next, or its last word), and pauses of more than
/// `BREAK` seconds made into lines of their own.
fn finish(mut lines: Vec<Line>, song: f64) -> Vec<Line> {
    // An empty timed line is a pause: kept as one if long enough, else dropped.
    for i in 0..lines.len() {
        if lines[i].text.trim().is_empty() && lines[i].words.is_empty() {
            let next = lines.get(i + 1).map_or(song, |n| n.start);
            lines[i].gap = next - lines[i].start >= 2.5;
            lines[i].end = next;
        }
    }
    lines.retain(|l| l.gap || !l.text.trim().is_empty() || !l.words.is_empty());
    for i in 0..lines.len() {
        let next = lines.get(i + 1).map_or(song.max(lines[i].start + 4.0), |n| n.start);
        if lines[i].end <= lines[i].start {
            let by_words = lines[i].words.last().map(|w| w.end).filter(|e| *e > lines[i].start);
            lines[i].end = by_words.unwrap_or(next).min(next.max(lines[i].start + 0.1));
        }
    }
    let mut out = Vec::new();
    let mut prev_end = 0.0;
    for l in lines {
        if !l.gap && out.last().is_none_or(|p: &Line| !p.gap) && l.start - prev_end >= BREAK {
            out.push(Line { start: prev_end, end: l.start, text: String::new(), words: vec![], gap: true });
        }
        prev_end = prev_end.max(l.end);
        out.push(l);
    }
    out
}

fn make(source: Source, lines: Vec<Line>, plain: &str, song: f64, credit: Option<(String, String)>) -> Option<Lyrics> {
    let lines = finish(lines, song);
    let plain = plain.trim().to_string();
    if lines.is_empty() && plain.is_empty() {
        return None;
    }
    let word_synced = lines.iter().any(|l| l.words.len() > 1);
    let plain = if plain.is_empty() { lines.iter().filter(|l| !l.gap).map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") } else { plain };
    Some(Lyrics { source, lines, plain, word_synced, credit, raw: None })
}

fn get(http: &reqwest::blocking::Client, url: reqwest::Url) -> Result<Option<Value>> {
    let r = http.get(url).header("User-Agent", AGENT).header("Lrclib-Client", AGENT).timeout(std::time::Duration::from_secs(12)).send()?;
    if r.status().as_u16() == 404 {
        return Ok(None);
    }
    Ok(Some(r.error_for_status()?.json()?))
}

fn unison(http: &reqwest::blocking::Client, artist: &str, name: &str, song: f64) -> Result<Option<Lyrics>> {
    let mut u = reqwest::Url::parse(UNISON)?;
    u.query_pairs_mut().append_pair("song", name).append_pair("artist", artist).append_pair("duration", &format!("{}", song.round() as u64));
    let Some(v) = get(http, u)? else { return Ok(None) };
    let d = if v["data"].is_object() { &v["data"] } else { &v };
    // A different song of the same name is worse than none.
    if let Some(len) = d["duration"].as_f64() {
        if (len - song).abs() > 6.0 {
            return Ok(None);
        }
    }
    let text = d["lyrics"].as_str().unwrap_or("");
    let lines = match d["format"].as_str() {
        Some("ttml") => parse_ttml(text),
        Some("lrc") => parse_lrc(text),
        _ => vec![],
    };
    let plain = if d["format"] == "plain" { text } else { "" };
    let who = d["submitter"]["displayName"].as_str().unwrap_or("").to_string();
    let page = d["videoId"].as_str().filter(|v| !v.is_empty()).map_or_else(|| "https://unison.betterlyrics.org".to_string(), |v| format!("https://unison.betterlyrics.org/song/{v}"));
    Ok(make(Source::Unison, lines, plain, song, Some((who, page))))
}

fn lrclib_record(v: &Value, source: Source, song: f64, stretch: f64) -> Option<Lyrics> {
    let mut lines = v["syncedLyrics"].as_str().map(parse_lrc).unwrap_or_default();
    for l in &mut lines {
        l.start *= stretch;
        if l.end > 0.0 {
            l.end *= stretch;
        }
    }
    let plain = if source == Source::Original { "" } else { v["plainLyrics"].as_str().unwrap_or("") };
    make(source, lines, plain, song, None)
}

/// LRCLIB: an exact match, else a search by artist and title, else by title alone; only
/// results about as long as the song, timed ones first.
fn lrclib(http: &reqwest::blocking::Client, artist: &str, name: &str, song: f64) -> Result<Option<Lyrics>> {
    let mut u = reqwest::Url::parse(&format!("{LRCLIB}/get"))?;
    u.query_pairs_mut().append_pair("artist_name", artist).append_pair("track_name", name).append_pair("duration", &format!("{}", song.round() as u64));
    if let Some(l) = get(http, u)?.as_ref().and_then(|v| lrclib_record(v, Source::Lrclib, song, 1.0)) {
        return Ok(Some(l));
    }
    let close = |v: &&Value| v["duration"].as_f64().is_some_and(|d| (d - song).abs() <= 4.0);
    for q in [format!("{artist} {name}"), name.to_string()] {
        let mut u = reqwest::Url::parse(&format!("{LRCLIB}/search"))?;
        u.query_pairs_mut().append_pair("q", &q);
        let Some(Value::Array(list)) = get(http, u)? else { continue };
        let best = list.iter().filter(close).find(|v| v["syncedLyrics"].is_string()).or_else(|| list.iter().filter(close).find(|v| v["plainLyrics"].is_string()));
        if let Some(l) = best.and_then(|v| lrclib_record(v, Source::Lrclib, song, 1.0)) {
            return Ok(Some(l));
        }
    }
    Ok(None)
}

/// A speed edit: the original's timed lyrics (by the same artist), stretched to the edit's
/// length. Only between ×0.6 and ×1.6 of the original.
fn original(http: &reqwest::blocking::Client, artist: &str, name: &str, song: f64) -> Result<Option<Lyrics>> {
    let mut u = reqwest::Url::parse(&format!("{LRCLIB}/search"))?;
    u.query_pairs_mut().append_pair("artist_name", artist).append_pair("track_name", name);
    let Some(Value::Array(list)) = get(http, u)? else { return Ok(None) };
    let best = list.iter().filter(|v| v["syncedLyrics"].is_string()).find(|v| v["duration"].as_f64().is_some_and(|d| d > 0.0 && (0.6..=1.6).contains(&(song / d))));
    Ok(best.and_then(|v| lrclib_record(v, Source::Original, song, song / v["duration"].as_f64().unwrap_or(song))))
}

/// Every source that has the song, best first (word-timed, then line-timed, then plain).
/// `secs` is the song's length.
pub fn fetch(http: &reqwest::blocking::Client, id: u64, uploader: &str, title: &str, secs: f64) -> Vec<Lyrics> {
    // The uploader's own come first, and are enough.
    match puff(http, id, secs) {
        Ok(Some(l)) => return vec![l],
        Ok(None) => {}
        Err(e) => eprintln!("lyrics: SoundPuff: {e}"),
    }
    let (artist, name) = query(uploader, title);
    if name.is_empty() {
        return vec![];
    }
    let (a1, n1, h1) = (artist.clone(), name.clone(), http.clone());
    let u = std::thread::spawn(move || unison(&h1, &a1, &n1, secs));
    let mut out = Vec::new();
    match lrclib(http, &artist, &name, secs) {
        Ok(Some(l)) => out.push(l),
        Ok(None) => {}
        Err(e) => eprintln!("lyrics: LRCLIB: {e}"),
    }
    match u.join() {
        Ok(Ok(Some(l))) => out.push(l),
        Ok(Err(e)) => eprintln!("lyrics: Unison: {e}"),
        _ => {}
    }
    if !out.iter().any(Lyrics::synced) && is_edit(title) {
        match original(http, &artist, &name, secs) {
            Ok(Some(l)) => out.push(l),
            Ok(None) => {}
            Err(e) => eprintln!("lyrics: original: {e}"),
        }
    }
    out.sort_by_key(|l| (!l.word_synced, !l.synced()));
    out
}

/// Which line is being sung at `pos` seconds (None before the first).
pub fn line_at(lines: &[Line], pos: f64) -> Option<usize> {
    lines.iter().rposition(|l| l.start <= pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_artist_and_title_and_drops_extras() {
        assert_eq!(query("someuploader", "Drake - God's Plan (prod. Cardo) [Free DL]"), ("Drake".into(), "God's Plan".into()));
        assert_eq!(query("Billie Eilish", "BIRDS OF A FEATHER"), ("Billie Eilish".into(), "BIRDS OF A FEATHER".into()));
        assert_eq!(query("pulpy", "Call my Phone(feat.zxlyc&ritztheplxgg)[prod.ritztheplxgg]"), ("pulpy".into(), "Call my Phone".into()));
        assert_eq!(query("a", "Song ft. B"), ("a".into(), "Song".into()));
        assert_eq!(query("Artist x Other", "転身（prod.1vansolo）"), ("Artist".into(), "転身".into()));
        assert_eq!(query("x", "The Weeknd - Blinding Lights sped up"), ("The Weeknd".into(), "Blinding Lights".into()));
        assert!(is_edit("Blinding Lights (Slowed + Reverb)"));
    }

    #[test]
    fn reads_lrc_with_several_stamps_and_words() {
        let l = parse_lrc("[ar:Someone]\n[00:12.50]first\n[00:20.00][01:00.00]chorus\n[00:30.25] <00:30.25>se <00:30.80>cond\n");
        let t: Vec<_> = l.iter().map(|l| (l.start, l.text.as_str())).collect();
        assert_eq!(t, vec![(12.5, "first"), (20.0, "chorus"), (30.25, "se cond"), (60.0, "chorus")]);
        assert_eq!(l[2].words.len(), 2);
        assert_eq!(l[2].words[0].end, 30.8);
        assert_eq!(line_at(&l, 5.0), None);
        assert_eq!(line_at(&l, 25.0), Some(1));
    }

    #[test]
    fn reads_ttml_words_syllables_and_background() {
        let x = r#"<tt><body><div><p begin="0:27.440" end="0:29.005"><span begin="0:27.440" end="0:27.594">I</span> <span begin="0:27.594" end="0:27.785">e</span><span begin="0:27.785" end="0:28.1">nough</span> <span ttm:role="x-bg"><span begin="0:28.2" end="0:28.6">oh</span> <span begin="0:28.6" end="0:29.0">yeah</span></span></p><p begin="1:00" end="1:02"><span begin="1:00" end="1:02">it&apos;s</span></p></div></body></tt>"#;
        let l = parse_ttml(x);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].text, "I enough (oh yeah)");
        assert_eq!(l[0].words.len(), 5);
        assert_eq!(l[0].words[3].start, 28.2);
        assert_eq!(l[1].text, "it's");
        let f = finish(l, 70.0);
        assert!(f[0].gap && !f[1].gap && f[2].gap && f[3].text == "it's");
    }

    #[test]
    #[ignore]
    fn finds_well_known_songs() {
        let http = reqwest::blocking::Client::new();
        let all = fetch(&http, 0, "The Weeknd", "Blinding Lights", 200.0);
        for l in &all {
            println!("{:?} {} lines {}", l.source, l.kind(), l.lines.len());
        }
        assert!(all.iter().any(|l| l.word_synced));
    }
}

/// Lyrics typed in the app, shown as they would look once on LRCLIB.
pub fn preview(lrc: &str, plain: &str, song: f64) -> Option<Lyrics> {
    make(Source::Lrclib, parse_lrc(lrc), plain, song, None)
}

/// `[mm:ss.xx]`, as LRC writes a time.
pub fn stamp(t: f64) -> String {
    let cs = (t.max(0.0) * 100.0).round() as u64;
    format!("[{:02}:{:02}.{:02}]", cs / 6000, cs / 100 % 60, cs % 100)
}

/// LRCLIB's proof of work: a nonce whose SHA-256 with the prefix is at most the target.
fn solve(prefix: &str, target: &str) -> Option<u64> {
    use sha2::{Digest, Sha256};
    let want: Vec<u8> = (0..target.len() / 2).filter_map(|i| u8::from_str_radix(&target[i * 2..i * 2 + 2], 16).ok()).collect();
    (0..u64::MAX).find(|n| Sha256::digest(format!("{prefix}{n}").as_bytes()).as_slice() <= want.as_slice())
}

/// Adds lyrics to LRCLIB. They can't be changed or taken back afterwards.
pub fn publish(http: &reqwest::blocking::Client, track: &str, artist: &str, album: &str, secs: f64, plain: &str, synced: &str) -> Result<()> {
    let c: Value = http.post(format!("{LRCLIB}/request-challenge")).header("User-Agent", AGENT).header("Lrclib-Client", AGENT).timeout(std::time::Duration::from_secs(20)).send()?.error_for_status()?.json()?;
    let (prefix, target) = (c["prefix"].as_str().unwrap_or_default(), c["target"].as_str().unwrap_or_default());
    let nonce = solve(prefix, target).ok_or_else(|| anyhow::anyhow!("no nonce"))?;
    let body = serde_json::json!({
        "trackName": track, "artistName": artist, "albumName": album, "duration": secs.round(),
        "plainLyrics": plain, "syncedLyrics": if synced.is_empty() { Value::Null } else { synced.into() },
    });
    let r = http.post(format!("{LRCLIB}/publish")).header("User-Agent", AGENT).header("Lrclib-Client", AGENT).header("X-Publish-Token", format!("{prefix}:{nonce}")).json(&body).timeout(std::time::Duration::from_secs(20)).send()?;
    if !r.status().is_success() {
        anyhow::bail!("{} {}", r.status(), r.text().unwrap_or_default());
    }
    Ok(())
}

#[cfg(test)]
mod publish_tests {
    #[test]
    fn stamp_and_solve() {
        assert_eq!(super::stamp(83.456), "[01:23.46]");
        let n = super::solve("abc", "0fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff").unwrap();
        use sha2::{Digest, Sha256};
        assert!(Sha256::digest(format!("abc{n}").as_bytes())[0] < 0x10);
    }
}

/// Pasted lyrics tidied for timing: section headings (`[Chorus]`, `(Verse 2)`, `【サビ】`)
/// and blank lines dropped, spaces evened out.
pub fn clean(text: &str) -> String {
    let head = regex::Regex::new(
        r"(?i)^(\[.*\]|【.*】|[(（]\s*(pre-?chorus|chorus|verse|intro|outro|bridge|hook|refrain|interlude|サビ|[a-d]メロ|間奏)[^)）]*[)）])$",
    )
    .expect("regex");
    text.lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty() && !head.is_match(l))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod clean_tests {
    #[test]
    fn drops_headings() {
        let t = "[Verse 1]\n  I said,   ooh  \n\n(Chorus)\n(oh oh)\n【サビ】\nHello";
        assert_eq!(super::clean(t), "I said, ooh\n(oh oh)\nHello");
    }
}
