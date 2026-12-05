//! Playback: only the next minute or so of the AAC HLS stream is downloaded (kept
//! compressed), and a decoder thread turns only the next few seconds of that into samples,
//! a window the output reads from that slides along as it plays. So a two-hour mix takes a
//! few MB, and a seek anywhere fetches the segment it lands in first.

use crate::i18n::tl;
use std::collections::VecDeque;
use std::io::Cursor;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use anyhow::{Context, Result};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::api::{Api, Track};

/// How far ahead of the play position samples are decoded.
const AHEAD_SECS: f64 = 8.0;
/// How far ahead of it the stream is downloaded.
const FETCH_SECS: f64 = 60.0;
/// Samples kept behind it (for `level`).
const BEHIND: usize = 4096;

/// The decoded samples around the play position.
pub struct Window {
    /// Sample index (all channels) of `buf[0]`.
    base: usize,
    buf: VecDeque<f32>,
    /// Next segment to decode into it.
    next: usize,
    /// The window was decoded through the last segment.
    finished: bool,
}

/// One song: its compressed segments (filled by the download thread) and decoded window.
pub struct Song {
    init: Vec<u8>,
    /// Downloaded segments near the play position (`None`: not fetched, or dropped).
    segs: Mutex<Vec<Option<Arc<[u8]>>>>,
    /// Start of each segment (samples, all channels): from the playlist, made exact once decoded.
    starts: Mutex<Vec<usize>>,
    count: usize,
    win: Mutex<Window>,
    /// Next sample the output plays.
    pub pos: AtomicUsize,
    pub channels: u16,
    pub rate: u32,
    /// The download reached the last segment.
    pub done: AtomicBool,
    pub cancel: AtomicBool,
}

impl Song {
    fn per_sec(&self) -> f64 {
        self.channels as f64 * self.rate as f64
    }
    pub fn position(&self) -> f64 {
        self.pos.load(Ordering::Relaxed) as f64 / self.per_sec()
    }
    fn seg_at(&self, p: usize) -> usize {
        self.starts.lock().unwrap()[..self.count].iter().rposition(|s| *s <= p).unwrap_or(0)
    }
    /// How far is downloaded from where it plays (seconds).
    pub fn buffered(&self) -> f64 {
        let k = self.seg_at(self.pos.load(Ordering::Relaxed));
        let segs = self.segs.lock().unwrap();
        let n = (k..self.count).find(|i| segs[*i].is_none()).unwrap_or(self.count);
        drop(segs);
        self.starts.lock().unwrap()[n] as f64 / self.per_sec()
    }
    pub fn seek(&self, secs: f64) {
        let max = ((self.starts.lock().unwrap()[self.count] as f64 / self.per_sec() - 0.05).max(0.0) * self.per_sec()) as usize;
        let at = ((secs.max(0.0) * self.per_sec()) as usize).min(max);
        self.pos.store(at - at % self.channels as usize, Ordering::Relaxed);
    }
    /// How loud it is right where it plays (RMS of the last ~25 ms), 0 to about 1.
    pub fn level(&self) -> f32 {
        let p = self.pos.load(Ordering::Relaxed);
        let w = self.win.lock().unwrap();
        let end = p.saturating_sub(w.base).min(w.buf.len());
        let from = end.saturating_sub(2048);
        if end == from {
            return 0.0;
        }
        let sum: f32 = w.buf.range(from..end).map(|x| x * x).sum();
        ((sum / (end - from) as f32).sqrt() * 2.5).min(1.0)
    }
    /// The last `n` frames before where it plays, mixed to mono (zeros where there's nothing).
    pub fn recent(&self, n: usize) -> Vec<f32> {
        let ch = self.channels.max(1) as usize;
        let p = self.pos.load(Ordering::Relaxed);
        let w = self.win.lock().unwrap();
        let end = p.saturating_sub(w.base).min(w.buf.len());
        let end = end - end % ch;
        let from = end.saturating_sub(n * ch);
        let mut out = vec![0.0; n - (end - from) / ch];
        let mut it = w.buf.range(from..end);
        while let Some(x) = it.next() {
            let mut sum = *x;
            for _ in 1..ch {
                sum += it.next().copied().unwrap_or(0.0);
            }
            out.push(sum / ch as f32);
        }
        out
    }
    pub fn ended(&self) -> bool {
        let w = self.win.lock().unwrap();
        w.finished && self.pos.load(Ordering::Relaxed) >= w.base + w.buf.len()
    }

    /// Keeps the window filled ahead of `pos`; restarts it where a seek lands outside it.
    fn decode_loop(this: Weak<Self>, mut dec: Option<Box<dyn Decoder>>) {
        let mut fmt = (0, 0);
        // Stops once the song is let go of (or cancelled).
        while let Some(s) = this.upgrade().filter(|s| !s.cancel.load(Ordering::Relaxed)) {
            if !s.decode_step(&mut dec, &mut fmt) {
                drop(s);
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }

    /// Decodes one more segment into the window if it needs one; false if there was nothing to do.
    fn decode_step(&self, dec: &mut Option<Box<dyn Decoder>>, fmt: &mut (u16, u32)) -> bool {
        let ahead = (AHEAD_SECS * self.per_sec()) as usize;
        {
            let p = self.pos.load(Ordering::Relaxed);
            let next = {
                let mut w = self.win.lock().unwrap();
                let end = w.base + w.buf.len();
                if p < w.base || p > end + self.per_sec() as usize {
                    // A seek: start over at the segment it falls in.
                    let starts = self.starts.lock().unwrap();
                    let k = starts[..self.count].iter().rposition(|s| *s <= p).unwrap_or(0);
                    w.base = starts[k];
                    w.buf.clear();
                    w.next = k;
                    w.finished = false;
                    *dec = None;
                }
                // Drop what has played.
                let drop = p.saturating_sub(w.base).saturating_sub(BEHIND).min(w.buf.len());
                w.buf.drain(..drop);
                w.base += drop;
                if w.next >= self.count {
                    w.finished = true;
                }
                (w.base + w.buf.len() < p + ahead && !w.finished).then_some(w.next)
            };
            let Some(k) = next else { return false };
            let Some(seg) = self.segs.lock().unwrap()[k].clone() else { return false };
            let pcm = if seg.is_empty() {
                Vec::new()
            } else {
                decode_segment(&self.init, &seg, dec, fmt).unwrap_or_else(|e| {
                    eprintln!("segment: {e}");
                    *dec = None;
                    Vec::new()
                })
            };
            let mut w = self.win.lock().unwrap();
            if w.next != k {
                return true; // a seek moved it meanwhile
            }
            let mut starts = self.starts.lock().unwrap();
            let start = w.base + w.buf.len();
            // Exact from here on: shift the later estimates by the difference.
            let diff = start as i64 - starts[k] as i64;
            if diff != 0 {
                for s in starts[k..].iter_mut() {
                    *s = (*s as i64 + diff).max(0) as usize;
                }
            }
            // A segment that failed plays as silence of its length.
            let pcm = if pcm.is_empty() { vec![0.0; starts[k + 1].saturating_sub(start)] } else { pcm };
            starts[k + 1] = start + pcm.len();
            w.buf.extend(pcm);
            w.next = k + 1;
            true
        }
    }

    /// Keeps the segments from just behind the play position to a minute ahead downloaded,
    /// and lets go of the rest.
    fn fetch_loop(this: Weak<Self>, api: Arc<Api>, urls: Vec<String>) {
        while let Some(s) = this.upgrade().filter(|s| !s.cancel.load(Ordering::Relaxed)) {
            let p = s.pos.load(Ordering::Relaxed);
            let cur = s.seg_at(p);
            let until = p + (FETCH_SECS * s.per_sec()) as usize;
            let want = {
                let starts = s.starts.lock().unwrap();
                let mut segs = s.segs.lock().unwrap();
                for (i, seg) in segs.iter_mut().enumerate() {
                    if i + 1 < cur || starts[i] > until + (20.0 * s.per_sec()) as usize {
                        *seg = None;
                    }
                }
                (cur..s.count).take_while(|i| starts[*i] <= until).find(|i| segs[*i].is_none())
            };
            let Some(i) = want else {
                drop(s);
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let url = urls[i].clone();
            drop(s); // not kept alive across the request
            let got = (0..3).find_map(|_| api.http.get(&url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).ok());
            let Some(s) = this.upgrade() else { return };
            // A segment that never comes is played as silence rather than stopping the rest.
            s.segs.lock().unwrap()[i] = Some(got.map_or_else(|| Arc::from(Vec::new()), |b| Arc::from(b.to_vec())));
            if i + 1 == s.count {
                s.done.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// What the output device reads: the song's buffer from `pos`, silence while it waits.
struct Reader {
    song: Arc<Song>,
    chunk: Vec<f32>,
    at: usize,
    volume: Arc<AtomicU64>,
    spatial_on: Arc<std::sync::atomic::AtomicBool>,
    spatial: Option<crate::spatial::Spatial>,
}

impl Iterator for Reader {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at >= self.chunk.len() {
            if self.song.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let p = self.song.pos.load(Ordering::Relaxed);
            let w = self.song.win.lock().unwrap();
            self.chunk.clear();
            let (base, len) = (w.base, w.buf.len());
            if p >= base && p < base + len {
                let end = (p + 2048).min(base + len);
                self.chunk.extend(w.buf.range(p - base..end - base));
                drop(w);
                // Only if no seek happened meanwhile.
                let _ = self.song.pos.compare_exchange(p, end, Ordering::Relaxed, Ordering::Relaxed);
            } else {
                let finished = w.finished && p >= base + len;
                drop(w);
                if finished {
                    return None;
                }
                self.chunk.resize(256 * self.song.channels as usize, 0.0);
            }
            if let Some(sp) = &mut self.spatial {
                let on = self.spatial_on.load(Ordering::Relaxed);
                sp.process(on, &mut self.chunk);
            }
            self.at = 0;
        }
        let v = f64::from_bits(self.volume.load(Ordering::Relaxed)) as f32;
        let s = self.chunk[self.at] * v;
        self.at += 1;
        Some(s)
    }
}

impl rodio::Source for Reader {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(self.song.channels).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(self.song.rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct Player {
    _sink: rodio::MixerDeviceSink,
    player: rodio::Player,
    pub volume: Arc<AtomicU64>,
    /// Spatial sound (headphones), on or off.
    pub spatial: Arc<std::sync::atomic::AtomicBool>,
}

impl Player {
    pub fn new() -> Result<Self> {
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
        sink.log_on_drop(false);
        let player = rodio::Player::connect_new(sink.mixer());
        Ok(Self { _sink: sink, player, volume: Arc::new(AtomicU64::new(0.8f64.to_bits())), spatial: Default::default() })
    }

    pub fn start(&self, song: Arc<Song>) {
        self.player.clear();
        let spatial = (song.channels == 2).then(|| crate::spatial::Spatial::new(song.rate));
        self.player.append(Reader { song, chunk: Vec::new(), at: 0, volume: self.volume.clone(), spatial_on: self.spatial.clone(), spatial });
        self.player.play();
    }
    pub fn set_paused(&self, paused: bool) {
        if paused { self.player.pause() } else { self.player.play() }
    }
    pub fn stop(&self) {
        self.player.clear();
    }
    pub fn set_spatial(&self, on: bool) {
        self.spatial.store(on, Ordering::Relaxed);
    }
    pub fn set_volume(&self, v: f64) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }
}

/// Resolves the track's stream and starts loading it; returns once the first segment is
/// decoded (so the format is known). The rest loads on the thread.
pub fn load(api: Arc<Api>, track: &Track) -> Result<Arc<Song>> {
    let playlist = api.playlist_url(track)?;
    let m3u8 = api.http.get(&playlist).send()?.error_for_status()?.text()?;
    let init_url = regex::Regex::new(r#"#EXT-X-MAP:URI="([^"]+)""#)?.captures(&m3u8).map(|c| c[1].to_string()).context(tl("EXT-X-MAP がありません"))?;
    let mut segs: Vec<String> = Vec::new();
    let mut durs: Vec<f64> = Vec::new();
    let mut dur = 0.0;
    for l in m3u8.lines() {
        if let Some(d) = l.strip_prefix("#EXTINF:") {
            dur = d.split(',').next().and_then(|d| d.trim().parse().ok()).unwrap_or(0.0);
        } else if !l.is_empty() && !l.starts_with('#') {
            segs.push(l.to_string());
            durs.push(dur);
        }
    }
    // The init segment and the first media segment at once: two round trips become one.
    let first_url = segs.first().context(tl("区切りがありません"))?.clone();
    let get = |u: &str| -> Result<Vec<u8>> { Ok(api.http.get(u).send()?.error_for_status()?.bytes()?.to_vec()) };
    let (init, first) = std::thread::scope(|sc| {
        let i = sc.spawn(|| get(&init_url));
        let f = get(&first_url);
        (i.join().unwrap_or_else(|_| Err(anyhow::anyhow!("init"))), f)
    });
    let (init, first) = (init?, first?);
    let mut dec: Option<Box<dyn Decoder>> = None;
    let mut fmt = (0u16, 0u32);
    let pcm = decode_segment(&init, &first, &mut dec, &mut fmt)?;
    let (channels, rate) = fmt;
    let per = channels as f64 * rate as f64;
    let mut starts = vec![0usize];
    let mut t = 0.0;
    for (k, d) in durs.iter().enumerate() {
        t += d;
        starts.push(if k == 0 { pcm.len() } else { (t * per) as usize });
    }
    let count = segs.len();
    let song = Arc::new(Song {
        init,
        segs: Mutex::new(std::iter::once(Some(Arc::from(first))).chain(std::iter::repeat_n(None, count - 1)).collect()),
        starts: Mutex::new(starts),
        count,
        win: Mutex::new(Window { base: 0, buf: pcm.into(), next: 1, finished: false }),
        pos: AtomicUsize::new(0),
        channels,
        rate,
        done: AtomicBool::new(count == 1),
        cancel: AtomicBool::new(false),
    });
    let w = Arc::downgrade(&song);
    std::thread::spawn(move || Song::decode_loop(w, dec));
    let w = Arc::downgrade(&song);
    std::thread::spawn(move || Song::fetch_loop(w, api, segs));
    Ok(song)
}

/// One media segment (with the init segment in front, for the reader), decoded with the
/// song's one decoder so its state carries over between segments (no clicks at the joins).
fn decode_segment(init: &[u8], seg: &[u8], dec: &mut Option<Box<dyn Decoder>>, fmt: &mut (u16, u32)) -> Result<Vec<f32>> {
    let mut bytes = Vec::with_capacity(init.len() + seg.len());
    bytes.extend_from_slice(init);
    bytes.extend_from_slice(seg);
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp4");
    let mut format = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())?.format;
    let track = format.default_track().context(tl("トラックがありません"))?;
    let tid = track.id;
    if dec.is_none() {
        *dec = Some(symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?);
    }
    let dec = dec.as_mut().unwrap();
    let mut out = Vec::new();
    loop {
        let pkt = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if pkt.track_id() != tid {
            continue;
        }
        let buf = dec.decode(&pkt)?;
        let spec = *buf.spec();
        *fmt = (spec.channels.count() as u16, spec.rate);
        let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        sb.copy_interleaved_ref(buf);
        out.extend_from_slice(sb.samples());
    }
    Ok(out)
}
