//! SoundCloud's own web API (api-v2), as soundcloud.com calls it. The client_id is read
//! from the site's scripts and fetched again when it's refused; signed in, requests also
//! carry the account's OAuth token, as the site's do.

use crate::i18n::{tl, tlf};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::blocking::Client;
use serde_json::Value;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140 Safari/537.36";
const SITE: &str = "https://soundcloud.com/";
pub const API: &str = "https://api-v2.soundcloud.com";

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub duration_ms: u64,
    pub artwork: Option<String>,
    /// Only a 30 s preview can be streamed (Go+).
    pub snipped: bool,
    /// The full-length AAC HLS transcoding, if any.
    pub transcoding: Option<String>,
    /// Only DRM-protected (encrypted) streams are offered: it can't be played here.
    pub drm: bool,
    /// The picked stream's MIME type ("audio/mp4…", "audio/mpeg", "audio/ogg; codecs=opus").
    pub mime: String,
    pub auth: String,
    pub plays: u64,
    pub genre: String,
    /// The uploader's notes (the description under the player on soundcloud.com).
    pub description: String,
    pub likes: u64,
    pub reposts: u64,
    pub comments: u64,
    /// When it went up, "2026-11-14T16:04:09Z".
    pub created: String,
    /// The waveform's heights (wave.sndcdn.com JSON).
    pub waveform: Option<String>,
    /// Who uploaded it (for "Go to artist").
    pub uploader: User,
    /// soundcloud.com/… (for "Copy link").
    pub permalink: String,
    /// The uploader lets it be downloaded (the site's Download).
    pub downloadable: bool,
}

#[derive(Clone, Debug)]
pub struct Comment {
    pub user: String,
    pub avatar: Option<String>,
    pub body: String,
    /// Where in the song it was left (ms), if it was.
    pub at_ms: Option<u64>,
    pub created: String,
    /// Who left it (for their page).
    pub who: User,
}

#[derive(Clone, Debug, Default)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub avatar: Option<String>,
    pub followers: u64,
    pub tracks: u64,
    pub verified: bool,
    /// The header picture on their profile, if they set one.
    pub banner: Option<String>,
    /// Their page on soundcloud.com.
    pub url: String,
    /// How many they follow, what they say about themselves, and their links (title, url).
    pub followings: u64,
    pub bio: String,
    pub links: Vec<(String, String)>,
}

/// One of the search box's suggestions with a picture: a person, a playlist, or a song.
#[derive(Clone, Debug)]
pub enum Hit {
    Card(Card),
    Track(Track),
}

/// The tabs of an artist's page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Top,
    Tracks,
    Reposts,
    Playlists,
    /// Who follows them, and whom they follow.
    Followers,
    Following,
    /// What they wrote about themselves, and their links.
    About,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    pub id: u64,
    pub title: String,
    pub artwork: Option<String>,
    pub count: u64,
    pub duration_ms: u64,
}

/// One row of the home page (soundcloud.com/discover): a title and its cards.
#[derive(Clone, Debug)]
pub struct Shelf {
    pub title: String,
    /// What SoundCloud calls the row ("soundcloud:selections:trending-by-genre-playlists").
    pub urn: String,
    /// The line under the title ("Relive the tracks that defined your 2026…"), if any.
    pub desc: String,
    pub items: Vec<Card>,
}

/// A tile in a row or grid: a playlist, one of SoundCloud's lists, or a person.
#[derive(Clone, Debug)]
pub struct Card {
    pub title: String,
    /// The line under it: who made it ("Scenes: Indie"), or followers for a person.
    pub sub: String,
    pub artwork: Option<String>,
    pub target: Target,
    /// The label SoundCloud's app puts on the picture ("TRENDING", "STATION"), if any.
    pub badge: Option<&'static str>,
}

/// What a soundcloud.com link points at.
pub enum Resolved {
    Track(Track),
    User(User),
    List(Card),
}

#[derive(Clone, Debug)]
pub enum Target {
    Playlist(u64),
    /// SoundCloud's own lists (Trending by genre, Your Mix): their tracks, by id.
    System(Vec<u64>),
    /// One of those known only by its urn (from the library): fetched when opened.
    SystemUrn(String),
    User(User),
}

impl Card {
    pub fn round(&self) -> bool {
        matches!(self.target, Target::User(_))
    }
}

/// A post in the feed: the track, who posted (or reposted) it, and when.
#[derive(Clone, Debug)]
pub struct FeedItem {
    pub track: Track,
    pub by: String,
    pub by_avatar: Option<String>,
    /// Who posted or reposted it (for their page).
    pub by_user: User,
    pub repost: bool,
    pub at: String,
}

/// A notification (soundcloud.com's bell): someone followed, liked, reposted or commented.
#[derive(Clone, Debug)]
pub struct Note {
    /// "affiliation" (a follow), "track-like", "track-repost", "comment", "playlist-like", …
    pub kind: String,
    pub user: User,
    /// The track or playlist it's about, or a comment's words.
    pub what: String,
    pub at: String,
}

/// The library's front page (soundcloud.com/you/library).
#[derive(Clone, Debug, Default)]
pub struct Overview {
    pub recent: Vec<Card>,
    pub likes: Vec<Track>,
    pub playlists: Vec<Card>,
    pub albums: Vec<Card>,
    pub stations: Vec<Card>,
    pub following: Vec<Card>,
}

/// A search's results, every kind.
#[derive(Clone, Debug, Default)]
pub struct SearchAll {
    pub tracks: Vec<Track>,
    pub users: Vec<User>,
    pub playlists: Vec<Card>,
    pub albums: Vec<Card>,
}

pub struct Page {
    pub tracks: Vec<Track>,
    pub next: Option<String>,
}

/// The server refused the sign-in (its token expired or was revoked), from an error's text.
pub fn is_unauthorized_text(e: &str) -> bool {
    e.contains("HTTP 401")
}

/// A token whose renewal just failed, and when: tried again only after a minute, so a
/// failed renewal isn't repeated by every request queued behind it.
#[derive(Default)]
pub struct RenewMemo(Option<(String, std::time::Instant)>);

impl RenewMemo {
    pub fn recent(&self, old: &str, now: std::time::Instant) -> bool {
        self.0.as_ref().is_some_and(|(t, at)| t == old && now.saturating_duration_since(*at) < std::time::Duration::from_secs(60))
    }

    pub fn note(&mut self, old: &str, now: std::time::Instant) {
        self.0 = Some((old.to_string(), now));
    }
}

pub struct Api {
    pub http: Client,
    client_id: Mutex<Option<String>>,
    /// The signed-in account's token.
    token: Mutex<Option<String>>,
    /// Held while a refused token is being renewed, so only one thread does it.
    renewing: Mutex<RenewMemo>,
    /// The library's lists, kept a few minutes: its tabs and overview share one fetch.
    lib_cache: Mutex<Option<(std::time::Instant, (Vec<Card>, Vec<Card>, Vec<Card>))>>,
    /// DataDome's pass for writes (likes and so on): the `datadome` cookie a CAPTCHA the user
    /// solved gave, and the browser's User-Agent it was given to (it's checked against it).
    datadome: Mutex<Option<(String, String)>>,
}

/// The start of the error a write refused by SoundCloud's bot check returns; the CAPTCHA's
/// address follows it. The app shows that page for the user to solve, then tries again.
pub const CAPTCHA: &str = "CAPTCHA:";

/// The CAPTCHA's address in an error from a refused write, if it was one.
pub fn captcha_url(err: &str) -> Option<&str> {
    err.strip_prefix(CAPTCHA)
}

fn datadome_path() -> std::path::PathBuf {
    crate::cache_root().join("datadome.txt")
}

impl Api {
    pub fn new() -> Result<Self> {
        let http = Client::builder().user_agent(UA).timeout(Duration::from_secs(30)).build()?;
        let datadome = std::fs::read_to_string(datadome_path()).ok().and_then(|s| {
            let (ua, v) = s.split_once('\n')?;
            Some((v.trim().to_string(), ua.to_string()))
        });
        Ok(Self { http, client_id: Mutex::new(None), token: Mutex::new(None), renewing: Mutex::new(RenewMemo::default()), lib_cache: Mutex::new(None), datadome: Mutex::new(datadome) })
    }

    fn fetch_client_id(&self) -> Result<String> {
        let html = self.http.get(SITE).send()?.text()?;
        let scripts = regex::Regex::new(r#"src="(https://a-v2\.sndcdn\.com/assets/[^"]+\.js)""#)?;
        let id = regex::Regex::new(r#"client_id\s*[:=]\s*"([A-Za-z0-9]{32})""#)?;
        let urls: Vec<String> = scripts.captures_iter(&html).map(|c| c[1].to_string()).collect();
        for url in urls.iter().rev() {
            let js = self.http.get(url).send()?.text()?;
            if let Some(c) = id.captures(&js) {
                return Ok(c[1].to_string());
            }
        }
        bail!("{}", tlf(tl("client_id が見つかりません ({} scripts)"), &[&urls.len()]))
    }

    /// The client_id: from memory, else the one saved last run, else read off the site
    /// (several requests, a second or two) and saved for next time.
    fn client_id(&self) -> Result<String> {
        let mut cid = self.client_id.lock().unwrap();
        if cid.is_none() {
            let saved = std::fs::read_to_string(cid_path()).ok().map(|s| s.trim().to_string()).filter(|s| s.len() == 32);
            *cid = Some(match saved {
                Some(s) => s,
                None => {
                    let fresh = self.fetch_client_id()?;
                    let _ = std::fs::create_dir_all(crate::cache_root());
                    let _ = std::fs::write(cid_path(), &fresh);
                    fresh
                }
            });
        }
        Ok(cid.clone().unwrap())
    }

    pub fn set_token(&self, token: Option<String>) {
        *self.lib_cache.lock().unwrap() = None;
        *self.token.lock().unwrap() = token;
    }

    /// GET with the client_id (and the token, signed in); a refused client_id (401/403) is
    /// fetched again once.
    /// Who the account follows, by id.
    pub fn following_ids(&self, me: u64) -> Result<std::collections::HashSet<u64>> {
        let j = self.get(&format!("{API}/users/{me}/followings/ids?limit=5000"))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect())
    }

    /// One user, in full (with their header picture).
    /// A user in full, with the links on their profile.
    pub fn user(&self, id: u64) -> Result<User> {
        let mut u = parse_user(&self.get(&format!("{API}/users/{id}"))?);
        if let Ok(j) = self.get(&format!("{API}/users/{id}/web-profiles")) {
            u.links = j
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    let url = w["url"].as_str()?.to_string();
                    let title = w["title"].as_str().filter(|t| !t.is_empty()).or(w["network"].as_str()).unwrap_or(&url).to_string();
                    Some((title, url))
                })
                .collect();
        }
        Ok(u)
    }

    /// What a soundcloud.com link is (short on.soundcloud.com links followed first).
    pub fn resolve(&self, url: &str) -> Result<Resolved> {
        let mut url = url.to_string();
        if url.contains("on.soundcloud.com") || url.contains("snd.sc") {
            url = self.http.get(&url).send()?.url().to_string();
        }
        let mut u = reqwest::Url::parse("https://api-v2.soundcloud.com/resolve")?;
        u.query_pairs_mut().append_pair("url", url.split('?').next().unwrap_or(&url));
        let v = self.get(u.as_str())?;
        Ok(match v["kind"].as_str().unwrap_or("") {
            "track" => Resolved::Track(parse_track(&v)),
            "user" => Resolved::User(parse_user(&v)),
            "playlist" => Resolved::List(Card {
                title: v["title"].as_str().unwrap_or("").into(),
                sub: v["user"]["username"].as_str().unwrap_or("").into(),
                artwork: v["artwork_url"].as_str().map(|a| a.replace("-large.", "-t500x500.")),
                target: Target::Playlist(v["id"].as_u64().unwrap_or(0)),
                badge: None,
            }),
            "system-playlist" => Resolved::List(Card {
                title: v["title"].as_str().unwrap_or("").into(),
                sub: v["short_description"].as_str().unwrap_or("").into(),
                artwork: v["artwork_url"].as_str().or(v["calculated_artwork_url"].as_str()).map(String::from),
                target: Target::SystemUrn(v["urn"].as_str().unwrap_or("").into()),
                badge: badge(&v),
            }),
            k => anyhow::bail!("{}", tlf(tl("この種類のリンクには対応していません: {}"), &[&k])),
        })
    }

    /// One GET with what's set now, no retries.
    fn get_once(&self, url: &str) -> Result<Value> {
        let cid = self.client_id()?;
        let sep = if url.contains('?') { '&' } else { '?' };
        let mut req = self.http.get(format!("{url}{sep}client_id={cid}"));
        if let Some(t) = self.token.lock().unwrap().clone() {
            req = req.header("Authorization", format!("OAuth {t}"));
        }
        let resp = req.send()?;
        if !resp.status().is_success() {
            bail!("HTTP {}", resp.status());
        }
        Ok(resp.json()?)
    }

    /// Whether the account takes this token.
    fn works(&self, token: &str) -> bool {
        let Ok(cid) = self.client_id() else { return false };
        self.http.get(format!("{API}/me?client_id={cid}")).header("Authorization", format!("OAuth {token}")).send().is_ok_and(|r| r.status().is_success())
    }

    /// The token `old` was refused (they last a few hours): a fresh one from the sign-in's
    /// own browser profile, kept and saved. False if there's none (signed out for real).
    pub fn renew(&self, old: &str) -> bool {
        let mut memo = self.renewing.lock().unwrap();
        // Another thread may have renewed it while this one waited.
        if self.token.lock().unwrap().as_deref().is_some_and(|t| t != old) {
            return true;
        }
        // Or just failed to: don't make every waiting request try again.
        if memo.recent(old, std::time::Instant::now()) {
            return false;
        }
        let mut bad = old.to_string();
        for _ in 0..3 {
            let Some(t) = crate::refresh_token(&bad) else { break };
            if self.works(&t) {
                let _ = std::fs::write(crate::token_path(), &t);
                *self.token.lock().unwrap() = Some(t);
                return true;
            }
            // The same one again: asking more won't change it.
            if t == bad {
                break;
            }
            bad = t;
        }
        memo.note(old, std::time::Instant::now());
        false
    }

    /// Puts the uploader's lyrics on SoundPuff's site (which checks with SoundCloud, using this
    /// sign-in, that they uploaded the track; the token isn't kept there). Returns the page.
    pub fn post_lyrics(&self, id: u64, plain: &str, synced: &str) -> Result<String> {
        let token = self.token.lock().unwrap().clone().context(tl("ログインが必要です"))?;
        let cid = self.client_id()?;
        let body = serde_json::json!({ "track_id": id, "plain": plain, "synced": if synced.is_empty() { Value::Null } else { synced.into() }, "client_id": cid });
        let r = self.http.post(format!("{}/api/lyrics", crate::lyrics::PUFF)).header("Authorization", format!("OAuth {token}")).json(&body).timeout(std::time::Duration::from_secs(20)).send()?;
        let st = r.status();
        let v: Value = r.json().unwrap_or_default();
        if !st.is_success() {
            bail!("{} ({st})", v["error"].as_str().unwrap_or("error"));
        }
        Ok(v["url"].as_str().unwrap_or_default().to_string())
    }

    /// A signed-in call to SoundPuff's lyrics API.
    fn puff(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value> {
        let token = self.token.lock().unwrap().clone().context(tl("ログインが必要です"))?;
        let cid = self.client_id()?;
        let mut req = self.http.request(method.clone(), format!("{}{path}", crate::lyrics::PUFF)).header("Authorization", format!("OAuth {token}")).timeout(std::time::Duration::from_secs(20));
        req = match body {
            Some(mut b) => {
                b["client_id"] = cid.into();
                req.json(&b)
            }
            None => req.query(&[("client_id", cid)]),
        };
        let r = req.send()?;
        let st = r.status();
        let v: Value = r.json().unwrap_or_default();
        if !st.is_success() {
            bail!("{} ({st})", v["error"].as_str().unwrap_or("error"));
        }
        Ok(v)
    }

    /// This account may add lyrics to anyone's songs (SoundPuff's admin, for requests).
    pub fn puff_admin(&self) -> Result<bool> {
        Ok(self.puff(reqwest::Method::GET, "/api/me", None)?["admin"].as_bool().unwrap_or(false))
    }

    /// Asks SoundPuff's admin to add a song's lyrics (it goes to their Discord).
    /// With `synced` (an LRC) it's lyrics already timed, for the admin to check and add.
    pub fn request_lyrics(&self, id: u64, lyrics: &str, synced: Option<&str>, note: &str) -> Result<()> {
        self.puff(reqwest::Method::POST, "/api/requests", Some(serde_json::json!({ "track_id": id, "lyrics": lyrics, "synced": synced, "note": note })))?;
        Ok(())
    }

    /// This account's own lyrics requests, newest first (for its notices).
    pub fn my_requests(&self) -> Result<Vec<LyrNote>> {
        let v = self.puff(reqwest::Method::GET, "/api/requests", None)?;
        Ok(v.as_array().map(|a| a.iter().map(|r| LyrNote {
            track_id: r["track_id"].as_u64().unwrap_or(0),
            title: r["title"].as_str().unwrap_or("").to_string(),
            artwork: r["artwork"].as_str().unwrap_or("").to_string(),
            created: r["created"].as_i64().unwrap_or(0),
            accepted: r["accepted"].as_i64(),
            rejected: r["rejected"].as_i64(),
            reason: r["reason"].as_str().unwrap_or("").to_string(),
        }).filter(|n| n.track_id != 0).collect()).unwrap_or_default())
    }

    /// Admin: the lyrics someone sent with their request for this song.
    /// (lyrics, timed LRC, who, their note) of the open request.
    pub fn requested_lyrics(&self, id: u64) -> Result<(String, String, String, String)> {
        let v = self.puff(reqwest::Method::GET, &format!("/api/requests/{id}"), None)?;
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Ok((s("lyrics"), s("synced"), s("username"), s("note")))
    }

    /// Admin: turns down the open requests for a song (they're told, with `reason`).
    pub fn reject_request(&self, id: u64, reason: &str) -> Result<()> {
        self.puff(reqwest::Method::POST, "/api/reject", Some(serde_json::json!({ "track_id": id, "reason": reason })))?;
        Ok(())
    }

    pub fn get(&self, url: &str) -> Result<Value> {
        for attempt in 0..2 {
            let cid = self.client_id()?;
            let sep = if url.contains('?') { '&' } else { '?' };
            let mut req = self.http.get(format!("{url}{sep}client_id={cid}"));
            if let Some(t) = self.token.lock().unwrap().clone() {
                req = req.header("Authorization", format!("OAuth {t}"));
            }
            let resp = req.send()?;
            let status = resp.status();
            let sent = self.token.lock().unwrap().clone();
            if status.as_u16() == 401 && attempt == 1 && sent.as_deref().is_some_and(|t| self.renew(t)) {
                return self.get_once(url);
            }
            // (Not for a stream's address: refused there means the track's permit ran out.)
            if (status.as_u16() == 401 || status.as_u16() == 403) && attempt == 0 && !url.contains("/media/") {
                // Refused: the saved one is stale. Read a new one off the site.
                *self.client_id.lock().unwrap() = None;
                let _ = std::fs::remove_file(cid_path());
                continue;
            }
            if !status.is_success() {
                bail!("HTTP {status}");
            }
            return Ok(resp.json()?);
        }
        unreachable!()
    }

    /// A PUT or DELETE (likes, reposts, a playlist's tracks), signed in.
    /// Keeps the pass a solved CAPTCHA gave (`datadome=…` as set by the page, or the bare value)
    /// for writes from now on, with the User-Agent of the browser that solved it.
    pub fn set_datadome(&self, cookie: &str, ua: &str) {
        let v = cookie.split(';').next().unwrap_or("").trim();
        let v = v.strip_prefix("datadome=").unwrap_or(v).to_string();
        if v.is_empty() {
            return;
        }
        let _ = std::fs::write(datadome_path(), format!("{ua}\n{v}"));
        *self.datadome.lock().unwrap() = Some((v, ua.to_string()));
    }

    fn send(&self, method: reqwest::Method, url: &str, body: Option<Value>) -> Result<()> {
        self.send_inner(method, url, body, true)
    }

    fn send_inner(&self, method: reqwest::Method, url: &str, body: Option<Value>, retry: bool) -> Result<()> {
        let (method2, body2) = (method.clone(), body.clone());
        let cid = self.client_id()?;
        let token = self.token.lock().unwrap().clone().context(tl("ログインが必要です"))?;
        let sep = if url.contains('?') { '&' } else { '?' };
        let mut req = self.http.request(method, format!("{url}{sep}client_id={cid}")).header("Authorization", format!("OAuth {token}"));
        if let Some((v, ua)) = self.datadome.lock().unwrap().clone() {
            req = req.header("Cookie", format!("datadome={v}")).header("User-Agent", ua);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send()?;
        let status = resp.status();
        if status.as_u16() == 401 && retry && self.renew(&token) {
            return self.send_inner(method2, url, body2, false);
        }
        if status.as_u16() == 403 {
            // SoundCloud's bot check (DataDome): its answer names a CAPTCHA for the user.
            let text = resp.text().unwrap_or_default();
            if let Some(u) = serde_json::from_str::<Value>(&text).ok().and_then(|j| j["url"].as_str().map(String::from)).filter(|u| u.contains("captcha-delivery.com")) {
                bail!("{CAPTCHA}{u}");
            }
        }
        if !status.is_success() {
            bail!("HTTP {status}");
        }
        Ok(())
    }

    /// Puts a track in the account's listening history: the "audio" play event soundcloud.com's
    /// player sends to its event gateway (the history is built from these; a POST to
    /// /me/play-history alone is accepted but not shown).
    pub fn record_play(&self, t: &Track, me: u64) -> Result<()> {
        let token = self.token.lock().unwrap().clone().ok_or_else(|| anyhow!("signed out"))?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let ms = now.as_millis() as u64;
        let anon = format!("{:016x}-{:08x}", ms, std::process::id());
        let payload = serde_json::json!({
            "action": "play",
            "track": format!("soundcloud:tracks:{}", t.id),
            "track_owner": format!("soundcloud:users:{}", t.uploader.id),
            "track_length": t.duration_ms,
            "track_authorization": t.auth,
            "protocol": "hls",
            "player_type": "MaestroHLS",
            "trigger": "manual",
            "source": "stream",
            "page_name": "stream:main",
            "playhead_position": 0,
            "user": format!("soundcloud:users:{me}"),
            "anonymous_id": anon,
            "client_id": 46941,
            "ts": ms,
            "url": "https://soundcloud.com/stream",
        });
        let body = serde_json::json!({
            "events": [{ "event": "audio", "version": "v1.27.47", "payload": payload }],
            "sent_at": iso_now(now.as_secs()),
            "auth_token": token,
        });
        let resp = self.http.post("https://no9pldds1lmn3.soundcloud.com/me")
            .header("Content-Type", "text/plain;charset=UTF-8")
            .header("Origin", "https://soundcloud.com")
            .body(body.to_string())
            .send()?;
        if !resp.status().is_success() {
            bail!("HTTP {}", resp.status());
        }
        Ok(())
    }

    /// The ids of the tracks the account liked and reposted.
    pub fn liked_reposted(&self) -> Result<(Vec<u64>, Vec<u64>)> {
        let ids = |j: Value| j["collection"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect::<Vec<_>>();
        let likes = ids(self.get(&format!("{API}/me/track_likes/ids?limit=5000"))?);
        let reposts = self.get(&format!("{API}/me/track_reposts/ids?limit=5000")).map(ids).unwrap_or_default();
        Ok((likes, reposts))
    }

    /// The ids of the tracks the account liked (one request; `liked_reposted` also asks for reposts).
    pub fn liked_ids(&self) -> Result<Vec<u64>> {
        let j = self.get(&format!("{API}/me/track_likes/ids?limit=5000"))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).collect())
    }

    pub fn set_like(&self, me: u64, track: u64, on: bool) -> Result<()> {
        let m = if on { reqwest::Method::PUT } else { reqwest::Method::DELETE };
        self.send(m, &format!("{API}/users/{me}/track_likes/{track}"), None)
    }

    pub fn set_repost(&self, track: u64, on: bool) -> Result<()> {
        let m = if on { reqwest::Method::PUT } else { reqwest::Method::DELETE };
        self.send(m, &format!("{API}/me/track_reposts/{track}"), None)
    }

    /// Adds a track to the end of one of the account's playlists.
    pub fn add_to_playlist(&self, playlist: u64, track: u64) -> Result<()> {
        let j = self.get(&format!("{API}/playlists/{playlist}"))?;
        let mut ids: Vec<u64> = j["tracks"].as_array().into_iter().flatten().filter_map(|t| t["id"].as_u64()).collect();
        if ids.contains(&track) {
            bail!("{}", tl("すでにこのプレイリストに入っています").to_string());
        }
        ids.push(track);
        self.send(reqwest::Method::PUT, &format!("{API}/playlists/{playlist}"), Some(serde_json::json!({ "playlist": { "tracks": ids } })))
    }

    /// The signed-in token (for yt-dlp).
    pub fn token(&self) -> Option<String> {
        self.token.lock().unwrap().clone()
    }

    pub fn search(&self, query: &str) -> Result<Page> {
        let q: String = url_escape(query);
        self.page(&format!("{API}/search/tracks?q={q}&limit=30&linked_partitioning=1"))
    }

    /// What the search box suggests as it's typed in (as soundcloud.com's): a few
    /// people, playlists and songs, and searches others made that start the same way.
    pub fn suggest(&self, query: &str) -> Result<(Vec<Hit>, Vec<String>)> {
        let q = url_escape(query);
        let hits = self.get(&format!("{API}/search?q={q}&limit=4"))?;
        let hits = hits["collection"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|it| match it["kind"].as_str() {
                Some("track") => Some(Hit::Track(parse_track(it))),
                _ => parse_card(it).map(Hit::Card),
            })
            .collect();
        let qs = self.get(&format!("{API}/search/queries?q={q}&limit=6")).map(|j| {
            j["collection"].as_array().into_iter().flatten().filter_map(|c| c["output"].as_str().map(String::from)).collect()
        });
        Ok((hits, qs.unwrap_or_default()))
    }

    /// Playlists (or albums) matching the query, as cards.
    pub fn search_lists(&self, query: &str, albums: bool) -> Result<Vec<Card>> {
        let kind = if albums { "albums" } else { "playlists_without_albums" };
        let j = self.get(&format!("{API}/search/{kind}?q={}&limit=20", url_escape(query)))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter_map(parse_card).collect())
    }

    /// Everything a search shows at once: songs, people, playlists and albums.
    pub fn search_all(&self, query: &str) -> Result<SearchAll> {
        std::thread::scope(|sc| {
            let users = sc.spawn(|| self.search_users(query).unwrap_or_default());
            let lists = sc.spawn(|| self.search_lists(query, false).unwrap_or_default());
            let albums = sc.spawn(|| self.search_lists(query, true).unwrap_or_default());
            let tracks = self.search(query)?.tracks;
            Ok(SearchAll {
                tracks,
                users: users.join().map_err(|_| anyhow!("thread"))?,
                playlists: lists.join().map_err(|_| anyhow!("thread"))?,
                albums: albums.join().map_err(|_| anyhow!("thread"))?,
            })
        })
    }

    /// Accounts matching the query, those with tracks first (as uploaded).
    pub fn search_users(&self, query: &str) -> Result<Vec<User>> {
        let j = self.get(&format!("{API}/search/users?q={}&limit=20", url_escape(query)))?;
        let users = j["collection"].as_array().context("collection がありません")?;
        Ok(users
            .iter()
            .filter(|u| u["track_count"].as_u64().unwrap_or(0) > 0)
            .map(parse_user)
            .collect())
    }

    /// The signed-in account. An error here with a token set means it's no longer valid.
    /// `get`, and the answer kept on disk as `name` (see `saved`).
    fn get_saved(&self, url: &str, name: &str) -> Result<Value> {
        let j = self.get(url)?;
        let dir = crate::cache_root().join("saved");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{name}.json")), j.to_string());
        Ok(j)
    }

    /// The last answer kept as `name`: shown at once on the next start while a fresh one is
    /// fetched (Home's shelves take the server a second or more).
    fn saved(name: &str) -> Option<Value> {
        serde_json::from_slice(&std::fs::read(crate::cache_root().join("saved").join(format!("{name}.json"))).ok()?).ok()
    }

    /// Forgets the kept answers (they're the account's own; on sign-out).
    pub fn forget_saved() {
        let _ = std::fs::remove_dir_all(crate::cache_root().join("saved"));
    }

    /// The account as last seen (`me`'s copy on disk), if any.
    pub fn me_saved() -> Option<User> {
        Self::saved("me").filter(|j| j["id"].as_u64().is_some()).map(|j| parse_user(&j))
    }

    /// Home's shelves as last seen, if any.
    pub fn home_saved() -> Option<Vec<Shelf>> {
        Self::saved("home").and_then(|j| parse_home(&j).ok()).filter(|s| !s.is_empty())
    }

    /// Recently played as last seen, if any.
    pub fn recent_saved() -> Option<Vec<Card>> {
        Self::saved("recent").map(|j| parse_recent(&j))
    }

    pub fn me(&self) -> Result<User> {
        let j = self.get_saved(&format!("{API}/me"), "me")?;
        anyhow::ensure!(j["id"].as_u64().is_some(), "{}", tl("アカウントを読めません").to_string());
        Ok(parse_user(&j))
    }

    /// The account's feed: tracks from those it follows (and their reposts), newest first.
    pub fn stream(&self) -> Result<Page> {
        self.page(&format!("{API}/stream?limit=40&linked_partitioning=1"))
    }

    /// Tracks a user liked, newest first.
    pub fn likes(&self, user_id: u64) -> Result<Page> {
        self.page(&format!("{API}/users/{user_id}/track_likes?limit=40&linked_partitioning=1"))
    }

    /// `my_playlists`, with pictures for the account's own lists that have none of their
    /// own: the library's answer carries no tracks, the profile's (one more request) does, so
    /// those show their first track's cover, as on soundcloud.com.
    pub fn my_playlists_with_art(&self, me: u64) -> Result<Vec<Playlist>> {
        let mut lists = self.my_playlists()?;
        if lists.iter().any(|p| p.artwork.is_none()) {
            if let Ok(own) = self.user_playlists(me) {
                let art: std::collections::HashMap<u64, String> = own.into_iter().filter_map(|p| Some((p.id, p.artwork?))).collect();
                for p in lists.iter_mut().filter(|p| p.artwork.is_none()) {
                    p.artwork = art.get(&p.id).cloned();
                }
            }
        }
        Ok(lists)
    }

    /// The account's playlists: its own and the ones it liked.
    pub fn my_playlists(&self) -> Result<Vec<Playlist>> {
        let j = self.get(&format!("{API}/me/library/all?limit=50&linked_partitioning=1"))?;
        let coll = j["collection"].as_array().context("collection がありません")?;
        Ok(coll.iter().filter_map(|it| it["playlist"].as_object().map(|_| &it["playlist"])).filter(|p| p["id"].as_u64().is_some()).map(parse_playlist).collect())
    }

    /// One tab of an artist's page.
    pub fn user_tab(&self, id: u64, tab: Tab) -> Result<Page> {
        let path = match tab {
            Tab::Top => format!("/users/{id}/toptracks"),
            Tab::Tracks => format!("/users/{id}/tracks"),
            Tab::Reposts => format!("/stream/users/{id}/reposts"),
            Tab::Playlists | Tab::Followers | Tab::Following | Tab::About => anyhow::bail!("not tracks"),
        };
        self.page(&format!("{API}{path}?limit=30&linked_partitioning=1"))
    }

    pub fn user_playlists(&self, id: u64) -> Result<Vec<Playlist>> {
        let j = self.get(&format!("{API}/users/{id}/playlists_without_albums?limit=50&linked_partitioning=1"))?;
        let coll = j["collection"].as_array().context("collection がありません")?;
        Ok(coll.iter().map(parse_playlist).collect())
    }

    /// The home page's rows, as soundcloud.com/discover shows them.
    /// The newest notifications.
    pub fn notifications(&self) -> Result<Vec<Note>> {
        let j = self.get(&format!("{API}/activities?limit=40&linked_partitioning=1"))?;
        Ok(j["collection"]
            .as_array()
            .context("collection がありません")?
            .iter()
            .filter(|a| a["user"].is_object())
            .map(|a| {
                let what = a["comment"]["body"].as_str().or(a["track"]["title"].as_str()).or(a["playlist"]["title"].as_str()).unwrap_or("");
                Note { kind: a["type"].as_str().unwrap_or("").into(), user: parse_user(&a["user"]), what: what.into(), at: a["created_at"].as_str().unwrap_or("").into() }
            })
            .collect())
    }

    pub fn home(&self) -> Result<Vec<Shelf>> {
        let j = self.get_saved(&format!("{API}/mixed-selections?limit=20"), "home")?;
        parse_home(&j)
    }

}

fn parse_recent(j: &Value) -> Vec<Card> {
    j["collection"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| ["system_playlist", "playlist", "user"].iter().find(|k| it[**k].is_object()).and_then(|k| parse_card(&it[*k])))
        .collect()
}

fn parse_home(j: &Value) -> Result<Vec<Shelf>> {
    let rows = j["collection"].as_array().context("collection がありません")?;
        Ok(rows
            .iter()
            .map(|m| Shelf {
                title: m["title"].as_str().unwrap_or("").into(),
                urn: m["urn"].as_str().unwrap_or("").into(),
                desc: m["description"].as_str().unwrap_or("").into(),
                items: m["items"]["collection"].as_array().into_iter().flatten().filter_map(parse_card).collect(),
            })
            .filter(|s: &Shelf| !s.items.is_empty())
            .collect())
}

impl Api {
    /// A card's tracks (not for a person).
    pub fn card_tracks(&self, t: &Target) -> Result<Vec<Track>> {
        match t {
            Target::Playlist(id) => self.playlist_tracks(*id),
            Target::System(ids) => self.fill_tracks(ids.iter().map(|id| serde_json::json!({ "id": id })).collect()),
            Target::SystemUrn(urn) => {
                let j = self.get(&format!("{API}/system-playlists/{urn}"))?;
                self.fill_tracks(j["tracks"].as_array().cloned().unwrap_or_default())
            }
            Target::User(_) => bail!("{}", tl("ユーザーです").to_string()),
        }
    }

    /// The feed: posts and reposts from those followed, newest first; `more` is the next page.
    pub fn feed(&self, more: Option<&str>) -> Result<(Vec<FeedItem>, Option<String>)> {
        let url = more.map(String::from).unwrap_or_else(|| format!("{API}/stream?limit=30&linked_partitioning=1"));
        let j = self.get(&url)?;
        let items = j["collection"]
            .as_array()
            .context("collection がありません")?
            .iter()
            .filter(|it| it["track"].is_object() && it["track"]["policy"] != "BLOCK")
            .map(|it| FeedItem {
                track: parse_track(&it["track"]),
                by: it["user"]["username"].as_str().unwrap_or("").into(),
                by_avatar: Some(it["user"]["avatar_url"].as_str().unwrap_or(DEFAULT_AVATAR).to_string()),
                by_user: parse_user(&it["user"]),
                repost: it["type"].as_str().is_some_and(|t| t.contains("repost")),
                at: it["created_at"].as_str().unwrap_or("").into(),
            })
            .collect();
        Ok((items, j["next_href"].as_str().map(String::from)))
    }

    /// A waveform's heights, 0..1, `n` of them.
    pub fn waveform(&self, url: &str, n: usize) -> Result<Vec<f32>> {
        let j: Value = self.http.get(url).send()?.error_for_status()?.json()?;
        let s: Vec<f32> = j["samples"].as_array().context(tl("samples がありません"))?.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect();
        let h = j["height"].as_f64().unwrap_or(140.0) as f32;
        anyhow::ensure!(!s.is_empty(), "{}", tl("空です").to_string());
        Ok((0..n).map(|k| s[k * s.len() / n..((k + 1) * s.len() / n).max(k * s.len() / n + 1)].iter().cloned().fold(0.0, f32::max) / h).collect())
    }

    /// Everything in the library: playlists, albums and stations (own and liked).
    fn library_all(&self) -> Result<(Vec<Card>, Vec<Card>, Vec<Card>)> {
        if let Some((at, v)) = self.lib_cache.lock().unwrap().as_ref() {
            if at.elapsed() < Duration::from_secs(300) {
                return Ok(v.clone());
            }
        }
        let v = self.library_all_fetch()?;
        *self.lib_cache.lock().unwrap() = Some((std::time::Instant::now(), v.clone()));
        Ok(v)
    }

    fn library_all_fetch(&self) -> Result<(Vec<Card>, Vec<Card>, Vec<Card>)> {
        let mut url = format!("{API}/me/library/all?limit=50&linked_partitioning=1");
        let (mut pls, mut albums, mut stations) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..6 {
            let j = self.get(&url)?;
            for it in j["collection"].as_array().into_iter().flatten() {
                let item = if it["playlist"].is_object() { &it["playlist"] } else { &it["system_playlist"] };
                let Some(card) = parse_card(item) else { continue };
                let urn = item["urn"].as_str().unwrap_or("");
                if item["is_album"] == true {
                    albums.push(card);
                } else if urn.contains("station") {
                    stations.push(card);
                } else {
                    pls.push(card);
                }
            }
            match j["next_href"].as_str() {
                Some(n) => url = n.to_string(),
                None => break,
            }
        }
        Ok((pls, albums, stations))
    }

    pub fn library_lists(&self, which: usize) -> Result<Vec<Card>> {
        let (a, b, c) = self.library_all()?;
        Ok([a, b, c].into_iter().nth(which).unwrap_or_default())
    }

    /// Who the account follows, as cards.
    pub fn following(&self, user_id: u64, limit: usize) -> Result<Vec<Card>> {
        let j = self.get(&format!("{API}/users/{user_id}/followings?limit={limit}&linked_partitioning=1"))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter_map(|u| parse_card(&{
            let mut u = u.clone();
            u["kind"] = "user".into();
            u
        })).collect())
    }

    /// Who follows a user, as cards.
    pub fn followers(&self, user_id: u64, limit: usize) -> Result<Vec<Card>> {
        let j = self.get(&format!("{API}/users/{user_id}/followers?limit={limit}&linked_partitioning=1"))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter_map(|u| parse_card(&{
            let mut u = u.clone();
            u["kind"] = "user".into();
            u
        })).collect())
    }

    /// Tracks played lately, newest first.
    pub fn history(&self) -> Result<Vec<Track>> {
        let j = self.get(&format!("{API}/me/play-history/tracks?limit=50&linked_partitioning=1"))?;
        Ok(j["collection"].as_array().into_iter().flatten().filter(|it| it["track"].is_object() && it["track"]["policy"] != "BLOCK").map(|it| parse_track(&it["track"])).collect())
    }

    /// The library's front page, its parts fetched at once.
    /// Playlists, lists and people played lately (the library's Recently played).
    pub fn recent(&self) -> Result<Vec<Card>> {
        let j = self.get_saved(&format!("{API}/me/play-history/contexts?limit=12&linked_partitioning=1"), "recent")?;
        Ok(parse_recent(&j))
    }

    pub fn overview(&self, user_id: u64) -> Result<Overview> {
        std::thread::scope(|sc| {
            let recent = sc.spawn(|| self.recent());
            let likes = sc.spawn(|| self.likes(user_id).map(|p| p.tracks));
            let lists = sc.spawn(|| self.library_all());
            let following = sc.spawn(|| self.following(user_id, 12));
            let (playlists, albums, stations) = lists.join().map_err(|_| anyhow!("thread"))??;
            Ok(Overview {
                recent: recent.join().map_err(|_| anyhow!("thread"))?.unwrap_or_default(),
                likes: likes.join().map_err(|_| anyhow!("thread"))?.unwrap_or_default(),
                playlists,
                albums,
                stations,
                following: following.join().map_err(|_| anyhow!("thread"))?.unwrap_or_default(),
            })
        })
    }

    /// All of a playlist's tracks in order. Only the first few come whole; the rest are
    /// ids, asked for in batches.
    pub fn playlist_tracks(&self, id: u64) -> Result<Vec<Track>> {
        let j = self.get(&format!("{API}/playlists/{id}"))?;
        self.fill_tracks(j["tracks"].as_array().cloned().unwrap_or_default())
    }

    /// Tracks by id, in the order given (ones that are gone or blocked are left out).
    pub fn tracks_by_ids(&self, ids: &[u64]) -> Result<Vec<Track>> {
        self.fill_tracks(ids.iter().map(|id| serde_json::json!({ "id": id })).collect())
    }

    /// Tracks in order, the bare ones (just an id) asked for in batches of 50.
    fn fill_tracks(&self, items: Vec<Value>) -> Result<Vec<Track>> {
        let missing: Vec<u64> = items.iter().filter(|t| t["title"].is_null()).filter_map(|t| t["id"].as_u64()).collect();
        let mut found = std::collections::HashMap::new();
        for chunk in missing.chunks(50) {
            let ids: Vec<String> = chunk.iter().map(u64::to_string).collect();
            let got = self.get(&format!("{API}/tracks?ids={}", ids.join("%2C")))?;
            for t in got.as_array().cloned().unwrap_or_default() {
                if let Some(id) = t["id"].as_u64() {
                    found.insert(id, t);
                }
            }
        }
        Ok(items
            .iter()
            .filter_map(|t| if t["title"].is_null() { t["id"].as_u64().and_then(|id| found.get(&id)) } else { Some(t) })
            .filter(|t| t["policy"] != "BLOCK")
            .map(parse_track)
            .collect())
    }

    pub fn page(&self, url: &str) -> Result<Page> {
        let j = self.get(url)?;
        let coll = j["collection"].as_array().context("collection がありません")?;
        let tracks = coll
            .iter()
            .map(|t| if t["track"].is_object() { &t["track"] } else { t })
            .filter(|t| t["kind"] == "track" && t["policy"] != "BLOCK")
            .map(parse_track)
            .collect();
        Ok(Page { tracks, next: j["next_href"].as_str().map(String::from) })
    }

    /// A track's comments, newest first; `more` is the next page's URL from last time.
    pub fn comments(&self, id: u64, more: Option<&str>) -> Result<(Vec<Comment>, Option<String>)> {
        let url = more.map(String::from).unwrap_or_else(|| format!("{API}/tracks/{id}/comments?threaded=0&filter_replies=0&limit=50&offset=0&linked_partitioning=1"));
        let j = self.get(&url)?;
        let list = j["collection"]
            .as_array()
            .context("collection がありません")?
            .iter()
            .map(|c| Comment {
                user: c["user"]["username"].as_str().unwrap_or("?").into(),
                avatar: Some(c["user"]["avatar_url"].as_str().unwrap_or(DEFAULT_AVATAR).replace("-large.", "-t300x300.")),
                body: c["body"].as_str().unwrap_or("").into(),
                at_ms: c["timestamp"].as_u64(),
                created: c["created_at"].as_str().unwrap_or("").into(),
                who: parse_user(&c["user"]),
            })
            .collect();
        Ok((list, j["next_href"].as_str().map(String::from)))
    }

    /// The signed HLS playlist URL of a track's AAC stream.
    pub fn playlist_url(&self, t: &Track) -> Result<String> {
        let tc = t.transcoding.as_deref().ok_or_else(|| anyhow!("{}", tl("再生できる形式がありません").to_string()))?;
        let j = self.get(&format!("{tc}?track_authorization={}", t.auth))?;
        j["url"].as_str().map(String::from).context(tl("再生URLが取れません"))
    }
}

/// Any tile-like item (playlist, system playlist, user) as a card.
fn parse_card(it: &Value) -> Option<Card> {
    let kind = it["kind"].as_str()?;
    let target = match kind {
        "playlist" => Target::Playlist(it["id"].as_u64()?),
        "system-playlist" => {
            let ids: Vec<u64> = it["tracks"].as_array().map(|t| t.iter().filter_map(|t| t["id"].as_u64()).collect()).unwrap_or_default();
            if ids.is_empty() { Target::SystemUrn(it["urn"].as_str().or_else(|| it["id"].as_str())?.to_string()) } else { Target::System(ids) }
        }
        "user" => Target::User(parse_user(it)),
        _ => return None,
    };
    let art = match &target {
        Target::User(u) => u.avatar.clone(),
        _ => it["artwork_url"]
            .as_str()
            .or_else(|| it["calculated_artwork_url"].as_str())
            .or_else(|| it["tracks"].as_array().and_then(|t| t.iter().find_map(|t| t["artwork_url"].as_str())))
            .or_else(|| it["user"]["avatar_url"].as_str())
            .map(|a| a.replace("-large.", "-t500x500.")),
    };
    let (title, sub) = match &target {
        Target::User(u) => (u.name.clone(), tlf(tl("フォロワー {}"), &[&crate::fmt_count(u.followers)])),
        Target::System(_) | Target::SystemUrn(_) => (it["title"].as_str().unwrap_or("").to_string(), it["short_description"].as_str().filter(|s| !s.is_empty()).or_else(|| it["user"]["username"].as_str()).unwrap_or("").to_string()),
        Target::Playlist(_) => (it["title"].as_str().unwrap_or("").to_string(), it["user"]["username"].as_str().unwrap_or("").to_string()),
    };
    Some(Card { title, sub, artwork: art, badge: badge(it), target })
}

/// The label for a system playlist's picture, as the official app: its pictures are only the
/// top track's cover ("artwork_url" is null), so the label says what the card is.
fn badge(it: &Value) -> Option<&'static str> {
    let feature = it["tracking_feature_name"].as_str().unwrap_or("");
    let urn = it["urn"].as_str().unwrap_or("");
    if feature.contains("trending") || urn.contains("trending") {
        Some("TRENDING")
    } else if urn.contains("station") {
        Some("STATION")
    } else {
        None
    }
}

/// What soundcloud.com shows for someone with no picture.
pub const DEFAULT_AVATAR: &str = "https://a1.sndcdn.com/images/default_avatar_large.png";

fn parse_user(u: &Value) -> User {
    User {
        id: u["id"].as_u64().unwrap_or(0),
        name: u["username"].as_str().unwrap_or("?").into(),
        avatar: Some(u["avatar_url"].as_str().unwrap_or(DEFAULT_AVATAR).replace("-large.", "-t300x300.")),
        followers: u["followers_count"].as_u64().unwrap_or(0),
        tracks: u["track_count"].as_u64().unwrap_or(0),
        verified: u["verified"].as_bool().unwrap_or(false),
        url: u["permalink_url"].as_str().unwrap_or("").into(),
        banner: u["visuals"]["visuals"][0]["visual_url"].as_str().map(String::from),
        followings: u["followings_count"].as_u64().unwrap_or(0),
        bio: u["description"].as_str().unwrap_or("").trim().into(),
        links: Vec::new(),
    }
}

fn parse_playlist(p: &Value) -> Playlist {
    Playlist {
        id: p["id"].as_u64().unwrap_or(0),
        title: p["title"].as_str().unwrap_or("(no title)").into(),
        // A playlist without its own picture shows its first track's.
        artwork: p["artwork_url"]
            .as_str()
            .or_else(|| p["tracks"].as_array().and_then(|t| t.iter().find_map(|t| t["artwork_url"].as_str())))
            .map(|a| a.replace("-large.", "-t300x300.")),
        count: p["track_count"].as_u64().unwrap_or(0),
        duration_ms: p["duration"].as_u64().unwrap_or(0),
    }
}

fn parse_track(t: &Value) -> Track {
    let tcs = t["media"]["transcodings"].as_array().cloned().unwrap_or_default();
    // Plain HLS, or HLS with its own AES-128 (not DRM); AAC, then MP3, then Opus. A full-length
    // one before a snipped preview (a protected song may still have a playable preview).
    let rank = |x: &Value| -> Option<(bool, bool, u8)> {
        let proto = x["format"]["protocol"].as_str()?;
        if proto != "hls" && proto != "encrypted-hls" {
            return None;
        }
        let m = x["format"]["mime_type"].as_str()?;
        let codec = if m.starts_with("audio/mp4") { 0 } else if m == "audio/mpeg" { 1 } else if m.contains("opus") { 2 } else { return None };
        Some((x["snipped"] == true, proto != "hls", codec))
    };
    let pick = tcs.iter().filter_map(|x| rank(x).map(|r| (r, x))).min_by_key(|(r, _)| *r).map(|(_, x)| x);
    let art = t["artwork_url"].as_str().or_else(|| t["user"]["avatar_url"].as_str());
    Track {
        id: t["id"].as_u64().unwrap_or(0),
        title: t["title"].as_str().map(printable).filter(|s| !s.is_empty()).unwrap_or_else(|| "(no title)".into()),
        // The credited artists when the uploader gave them (as the official app shows),
        // else the uploader's name.
        artist: {
            let credit = t["publisher_metadata"]["artist"].as_str().map(printable).unwrap_or_default();
            if credit.trim().is_empty() { printable(t["user"]["username"].as_str().unwrap_or("")) } else { credit }
        },
        duration_ms: t["duration"].as_u64().unwrap_or(0),
        artwork: art.map(|a| a.replace("-large.", "-t300x300.")),
        snipped: t["policy"] == "SNIP" || pick.is_some_and(|x| x["snipped"] == true),
        transcoding: pick.and_then(|x| x["url"].as_str()).map(String::from),
        mime: pick.and_then(|x| x["format"]["mime_type"].as_str()).unwrap_or("").into(),
        drm: pick.is_none() && tcs.iter().any(|x| x["format"]["protocol"].as_str().is_some_and(|p| p.contains("encrypted"))),
        auth: t["track_authorization"].as_str().unwrap_or("").into(),
        plays: t["playback_count"].as_u64().unwrap_or(0),
        genre: t["genre"].as_str().unwrap_or("").into(),
        description: t["description"].as_str().unwrap_or("").trim().into(),
        likes: t["likes_count"].as_u64().unwrap_or(0),
        reposts: t["reposts_count"].as_u64().unwrap_or(0),
        comments: t["comment_count"].as_u64().unwrap_or(0),
        created: t["created_at"].as_str().unwrap_or("").into(),
        waveform: t["waveform_url"].as_str().map(String::from),
        uploader: parse_user(&t["user"]),
        permalink: t["permalink_url"].as_str().unwrap_or("").into(),
        downloadable: t["downloadable"] == true && t["has_downloads_left"] != false,
    }
}

fn cid_path() -> std::path::PathBuf {
    crate::cache_root().join("client_id.txt")
}

fn url_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Seconds since 1970 as "2026-12-05T06:53:18Z".
fn iso_now(secs: u64) -> String {
    let (d, s) = ((secs / 86400) as i64, secs % 86400);
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod live {
    #[test]
    #[ignore]
    fn resolves_a_user_and_a_short_link() {
        let api = super::Api::new().unwrap();
        match api.resolve("https://soundcloud.com/soundcloud").unwrap() {
            super::Resolved::User(u) => assert!(!u.name.is_empty()),
            _ => panic!("not a user"),
        }
    }
}

/// One of this account's lyrics requests: `accepted` is when the admin added the lyrics (ms).
#[derive(Clone, Debug)]
pub struct LyrNote {
    pub track_id: u64,
    pub title: String,
    pub artwork: String,
    pub created: i64,
    pub accepted: Option<i64>,
    /// Turned down instead, when, and why.
    pub rejected: Option<i64>,
    pub reason: String,
}

impl LyrNote {
    /// When it was settled (accepted or turned down).
    pub fn at(&self) -> Option<i64> {
        self.accepted.or(self.rejected)
    }
}

/// `s` without what can't be drawn: control characters (C0, C1) and the invisible
/// variation selectors some names are made of, which show as boxes.
pub fn printable(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c as u32, 0xFE00..=0xFE0E | 0xE0100..=0xE01EF | 0x200B | 0xFEFF))
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod printable_tests {
    #[test]
    fn drops_what_shows_as_boxes() {
        assert_eq!(super::printable("\u{81}\u{8d} \u{fe0e}\u{fe0e}"), "");
        assert_eq!(super::printable("a\u{fe0e}b ❤️"), "ab ❤️");
    }
}
