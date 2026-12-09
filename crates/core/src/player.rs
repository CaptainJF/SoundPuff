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
    /// How its segments are packed.
    kind: Kind,
    /// The AES-128 key, when the stream is (plain HLS-)encrypted.
    key: Option<Key>,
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
    fn decode_loop(this: Weak<Self>, mut dec: Option<Dec>) {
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
    fn decode_step(&self, dec: &mut Option<Dec>, fmt: &mut (u16, u32)) -> bool {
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
                decode_segment(&self.init, &seg, dec, fmt, self.kind).unwrap_or_else(|e| {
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
            let got = got.and_then(|b| match &s.key {
                Some(k) => k.open(i, &b),
                None => Some(b.to_vec()),
            });
            // A segment that never comes is played as silence rather than stopping the rest.
            s.segs.lock().unwrap()[i] = Some(got.map_or_else(|| Arc::from(Vec::new()), Arc::from));
            if i + 1 == s.count {
                s.done.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Sound settings shared with every song's reader: playback speed (pitch goes with it, as
/// nightcore) and the equalizer preset.
pub struct Fx {
    speed: AtomicU64,
    eq: AtomicUsize,
}

impl Fx {
    pub fn speed(&self) -> f64 {
        f64::from_bits(self.speed.load(Ordering::Relaxed))
    }
}

/// The equalizer presets: (low shelf at 100 Hz, peak at 2.5 kHz, high shelf at 8 kHz), in dB.
pub const EQ_PRESETS: [[f32; 3]; 5] = [[0.0, 0.0, 0.0], [7.0, 0.0, -1.0], [-2.0, 4.0, 1.5], [-1.0, 0.0, 6.0], [4.0, -2.0, 4.0]];

/// One biquad (RBJ cookbook), state per channel.
#[derive(Clone)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: Vec<[f32; 4]>,
}

impl Biquad {
    /// kind 0: low shelf, 1: peak, 2: high shelf.
    fn new(kind: u8, f0: f32, db: f32, rate: u32, ch: usize) -> Self {
        let a = 10f32.powf(db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / rate as f32;
        let (cs, sn) = (w0.cos(), w0.sin());
        let (b0, b1, b2, a0, a1, a2);
        match kind {
            1 => {
                let alpha = sn / (2.0 * 1.0);
                b0 = 1.0 + alpha * a;
                b1 = -2.0 * cs;
                b2 = 1.0 - alpha * a;
                a0 = 1.0 + alpha / a;
                a1 = -2.0 * cs;
                a2 = 1.0 - alpha / a;
            }
            _ => {
                let alpha = sn / 2.0 * std::f32::consts::SQRT_2;
                let sq = 2.0 * a.sqrt() * alpha;
                let k = if kind == 0 { 1.0 } else { -1.0 };
                b0 = a * ((a + 1.0) - k * (a - 1.0) * cs + sq);
                b1 = k * 2.0 * a * ((a - 1.0) - k * (a + 1.0) * cs);
                b2 = a * ((a + 1.0) - k * (a - 1.0) * cs - sq);
                a0 = (a + 1.0) + k * (a - 1.0) * cs + sq;
                a1 = -k * 2.0 * ((a - 1.0) + k * (a + 1.0) * cs);
                a2 = (a + 1.0) + k * (a - 1.0) * cs - sq;
            }
        }
        Self { b: [b0 / a0, b1 / a0, b2 / a0], a: [a1 / a0, a2 / a0], z: vec![[0.0; 4]; ch] }
    }
    fn run(&mut self, x: f32, c: usize) -> f32 {
        let z = &mut self.z[c];
        let y = self.b[0] * x + self.b[1] * z[0] + self.b[2] * z[1] - self.a[0] * z[2] - self.a[1] * z[3];
        *z = [x, z[0], y, z[2]];
        y
    }
}

/// What the output device reads: the song's buffer from `pos` (silence while it waits), at
/// the chosen speed, through the equalizer, faded in or out for a crossfade.
struct Reader {
    song: Arc<Song>,
    chunk: Vec<f32>,
    at: usize,
    volume: Arc<AtomicU64>,
    spatial_on: Arc<std::sync::atomic::AtomicBool>,
    spatial: Option<crate::spatial::Spatial>,
    fx: Arc<Fx>,
    /// Source frames not yet played (interleaved) and where in them it plays (frames).
    src: Vec<f32>,
    sp: f64,
    eq: (usize, Vec<Biquad>),
    /// Fading in: (frames left, frames in all).
    fade_in: (usize, usize),
    /// Asked to fade out over this many frames (0: not); then (left, all).
    fade_req: Arc<AtomicUsize>,
    fade_out: Option<(usize, usize)>,
    /// Where the song should go on from if nothing jumped (a seek, a gap of silence).
    expect: usize,
    /// Playing silence while the song downloads.
    gap: bool,
    /// Easing in after a jump, so the wave doesn't step and click: frames left.
    ramp: usize,
}

/// About 8 ms: long enough to hide a jump in the wave, too short to hear as a fade.
const DECLICK_SECS: f64 = 0.008;

impl Reader {
    /// Adds the next stretch of the song, as it is stored, to `src` (false once it has all played).
    fn raw(&mut self) -> bool {
        if self.song.cancel.load(Ordering::Relaxed) {
            return false;
        }
        let p = self.song.pos.load(Ordering::Relaxed);
        let jumped = p != self.expect;
        if jumped {
            self.declick_out();
        }
        let w = self.song.win.lock().unwrap();
        let (base, len) = (w.base, w.buf.len());
        if p >= base && p < base + len {
            let end = (p + 2048).min(base + len);
            let from = self.src.len();
            self.src.extend(w.buf.range(p - base..end - base));
            drop(w);
            if jumped || self.gap {
                self.ramp = self.declick_len();
            }
            self.ease_in(from);
            self.gap = false;
            self.expect = end;
            // Only if no seek happened meanwhile.
            let _ = self.song.pos.compare_exchange(p, end, Ordering::Relaxed, Ordering::Relaxed);
            true
        } else {
            let finished = w.finished && p >= base + len;
            drop(w);
            if finished {
                return false;
            }
            let n = self.src.len() + 256 * self.song.channels as usize;
            self.src.resize(n, 0.0);
            self.gap = true;
            self.expect = p;
            true
        }
    }

    fn declick_len(&self) -> usize {
        ((self.song.rate as f64 * DECLICK_SECS) as usize).max(1)
    }

    /// Before a jump: what's still queued of the old place ends in a quick fade, not a cut.
    fn declick_out(&mut self) {
        let ch = self.song.channels.max(1) as usize;
        let start = (self.sp as usize + 1) * ch;
        if start >= self.src.len() {
            return;
        }
        let n = self.declick_len().min((self.src.len() - start) / ch);
        self.src.truncate(start + n * ch);
        for (k, fr) in self.src[start..].chunks_mut(ch).enumerate() {
            let g = 1.0 - (k + 1) as f32 / (n + 1) as f32;
            fr.iter_mut().for_each(|x| *x *= g);
        }
    }

    /// After a jump: the new place comes in over a few ms.
    fn ease_in(&mut self, from: usize) {
        if self.ramp == 0 {
            return;
        }
        let ch = self.song.channels.max(1) as usize;
        let all = self.declick_len();
        for fr in self.src[from..].chunks_mut(ch) {
            if self.ramp == 0 {
                break;
            }
            let g = 1.0 - self.ramp as f32 / all as f32;
            fr.iter_mut().for_each(|x| *x *= g);
            self.ramp -= 1;
        }
    }

    /// Fills `chunk` with the next 512 frames (fewer at the very end); false when there's none.
    fn fill(&mut self) -> bool {
        let ch = self.song.channels.max(1) as usize;
        let speed = self.fx.speed().clamp(0.5, 2.0);
        self.chunk.clear();
        // 1.0x: frames straight through, no interpolation.
        if speed == 1.0 && self.sp.fract() == 0.0 {
            let i = self.sp as usize;
            let cut = (i * ch).min(self.src.len());
            self.src.drain(..cut);
            self.sp = 0.0;
            while self.src.len() < 512 * ch {
                if !self.raw() {
                    break;
                }
            }
            let n = self.src.len().min(512 * ch);
            self.chunk.extend(self.src.drain(..n));
        } else {
        'out: for _ in 0..512 {
            let mut i = self.sp as usize;
            while (i + 1) * ch >= self.src.len() {
                // Keep from the frame it's at; fetch more.
                let cut = (i * ch).min(self.src.len());
                self.src.drain(..cut);
                self.sp -= (cut / ch) as f64;
                i = self.sp as usize;
                if !self.raw() {
                    break 'out;
                }
            }
            let f = (self.sp - i as f64) as f32;
            for c in 0..ch {
                let a = self.src[i * ch + c];
                let b = self.src[(i + 1) * ch + c];
                self.chunk.push(a + (b - a) * f);
            }
            self.sp += speed;
        }
        }
        if self.chunk.is_empty() {
            return false;
        }
        // The equalizer (filters made again when the preset changes).
        let preset = self.fx.eq.load(Ordering::Relaxed).min(EQ_PRESETS.len() - 1);
        if self.eq.0 != preset || self.eq.1.is_empty() {
            let g = EQ_PRESETS[preset];
            let rate = self.song.rate;
            self.eq = (preset, vec![Biquad::new(0, 100.0, g[0], rate, ch), Biquad::new(1, 2500.0, g[1], rate, ch), Biquad::new(2, 8000.0, g[2], rate, ch)]);
        }
        if preset != 0 {
            // A little headroom so boosts don't clip.
            let pre = 10f32.powf(-EQ_PRESETS[preset].iter().cloned().fold(0.0, f32::max) / 2.0 / 20.0);
            for (k, x) in self.chunk.iter_mut().enumerate() {
                let c = k % ch;
                let mut y = *x * pre;
                for f in &mut self.eq.1 {
                    y = f.run(y, c);
                }
                *x = y;
            }
        }
        if let Some(sp) = &mut self.spatial {
            let on = self.spatial_on.load(Ordering::Relaxed);
            sp.process(on, &mut self.chunk);
        }
        // Crossfade: equal-power curves.
        let want = self.fade_req.load(Ordering::Relaxed);
        if want > 0 && self.fade_out.is_none() {
            self.fade_out = Some((want, want));
        }
        if self.fade_in.0 > 0 || self.fade_out.is_some() {
            for fr in self.chunk.chunks_mut(ch) {
                let mut g = 1.0;
                if self.fade_in.0 > 0 {
                    let t = 1.0 - self.fade_in.0 as f32 / self.fade_in.1 as f32;
                    g *= (t * std::f32::consts::FRAC_PI_2).sin();
                    self.fade_in.0 -= 1;
                }
                if let Some((left, all)) = &mut self.fade_out {
                    let t = *left as f32 / *all as f32;
                    g *= (t * std::f32::consts::FRAC_PI_2).sin();
                    *left = left.saturating_sub(1);
                }
                for x in fr {
                    *x *= g;
                }
            }
        }
        true
    }
}

impl Iterator for Reader {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at >= self.chunk.len() {
            if self.fade_out.is_some_and(|(left, _)| left == 0) {
                // Faded out: let the next song have the stage.
                self.song.cancel.store(true, Ordering::Relaxed);
                return None;
            }
            if !self.fill() {
                return None;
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
    /// Two, so the next song can start while the last one fades out.
    players: [rodio::Player; 2],
    cur: AtomicUsize,
    /// The song playing now's fade-out handle.
    fade: Mutex<Arc<AtomicUsize>>,
    pub volume: Arc<AtomicU64>,
    /// Spatial sound (headphones), on or off.
    pub spatial: Arc<std::sync::atomic::AtomicBool>,
    pub fx: Arc<Fx>,
}

impl Player {
    pub fn new() -> Result<Self> {
        Self::new_on(None)
    }

    /// Playing on the output device with this id (see `output_devices`), else the default.
    pub fn new_on(id: Option<&str>) -> Result<Self> {
        use rodio::cpal::traits::{DeviceTrait, HostTrait};
        let device = id.and_then(|want| {
            rodio::cpal::default_host().output_devices().ok()?.find(|d| d.id().ok().is_some_and(|i| i.to_string() == want))
        });
        let mut sink = match device {
            Some(d) => rodio::DeviceSinkBuilder::from_device(d)?.open_sink_or_fallback()?,
            None => rodio::DeviceSinkBuilder::open_default_sink()?,
        };
        sink.log_on_drop(false);
        let players = [rodio::Player::connect_new(sink.mixer()), rodio::Player::connect_new(sink.mixer())];
        Ok(Self {
            _sink: sink,
            players,
            cur: AtomicUsize::new(0),
            fade: Mutex::new(Default::default()),
            volume: Arc::new(AtomicU64::new(0.8f64.to_bits())),
            spatial: Default::default(),
            fx: Arc::new(Fx { speed: AtomicU64::new(1.0f64.to_bits()), eq: AtomicUsize::new(0) }),
        })
    }

    fn reader(&self, song: Arc<Song>, fade_in_secs: f64) -> Reader {
        let spatial = (song.channels == 2).then(|| crate::spatial::Spatial::new(song.rate));
        let fi = (fade_in_secs * song.rate as f64) as usize;
        let fade_req: Arc<AtomicUsize> = Default::default();
        *self.fade.lock().unwrap() = fade_req.clone();
        Reader {
            song,
            chunk: Vec::new(),
            at: 0,
            volume: self.volume.clone(),
            spatial_on: self.spatial.clone(),
            spatial,
            fx: self.fx.clone(),
            src: Vec::new(),
            sp: 0.0,
            eq: (0, Vec::new()),
            fade_in: (fi, fi.max(1)),
            fade_req,
            fade_out: None,
            // Anything but where it is: starting mid-song eases in too.
            expect: usize::MAX,
            gap: false,
            ramp: 0,
        }
    }

    pub fn start(&self, song: Arc<Song>) {
        for p in &self.players {
            p.clear();
        }
        let r = self.reader(song, 0.0);
        let p = &self.players[self.cur.load(Ordering::Relaxed)];
        p.append(r);
        p.play();
    }
    /// Starts `song` fading in over `secs` while the one playing fades out.
    pub fn crossfade(&self, song: Arc<Song>, secs: f64) {
        let rate = song.rate as f64;
        self.fade.lock().unwrap().store(((secs * rate) as usize).max(1), Ordering::Relaxed);
        let n = 1 - self.cur.load(Ordering::Relaxed);
        self.cur.store(n, Ordering::Relaxed);
        let r = self.reader(song, secs);
        self.players[n].clear();
        self.players[n].append(r);
        self.players[n].play();
    }
    pub fn set_paused(&self, paused: bool) {
        for p in &self.players {
            if paused { p.pause() } else { p.play() }
        }
    }
    pub fn stop(&self) {
        for p in &self.players {
            p.clear();
        }
    }
    pub fn set_spatial(&self, on: bool) {
        self.spatial.store(on, Ordering::Relaxed);
    }
    pub fn set_volume(&self, v: f64) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }
    pub fn set_speed(&self, v: f64) {
        self.fx.speed.store(v.to_bits(), Ordering::Relaxed);
    }
    pub fn set_eq(&self, preset: usize) {
        self.fx.eq.store(preset, Ordering::Relaxed);
    }
}

/// Resolves the track's stream and starts loading it; returns once the first segment is
/// decoded (so the format is known). The rest loads on the thread.
pub fn load(api: Arc<Api>, track: &Track) -> Result<Arc<Song>> {
    match load_once(api.clone(), track) {
        Ok(s) => Ok(s),
        Err(e) => {
            // Most often the track's permit (track_authorization) has run out: the list it
            // came from was fetched a while ago. A fresh copy of the track carries a new one.
            match api.tracks_by_ids(&[track.id]).ok().and_then(|v| v.into_iter().next()) {
                Some(fresh) => load_once(api, &fresh),
                None => Err(e),
            }
        }
    }
}

fn load_once(api: Arc<Api>, track: &Track) -> Result<Arc<Song>> {
    let Hls { init_url, segs, durs, key } = playlist(&api, track)?;
    // The init segment and the first media segment at once: two round trips become one.
    let first_url = segs.first().context(tl("区切りがありません"))?.clone();
    let get = |u: &str| -> Result<Vec<u8>> { Ok(api.http.get(u).send()?.error_for_status()?.bytes()?.to_vec()) };
    let (init, first) = std::thread::scope(|sc| {
        let i = sc.spawn(|| init_url.as_deref().map_or_else(|| Ok(Vec::new()), get));
        let f = get(&first_url);
        (i.join().unwrap_or_else(|_| Err(anyhow::anyhow!("init"))), f)
    });
    let (init, first) = (init?, first?);
    let first = match &key {
        Some(k) => k.open(0, &first).context("decrypt")?,
        None => first,
    };
    let kind = Kind::of(track, &init, &first);
    let mut dec: Option<Dec> = None;
    let mut fmt = (0u16, 0u32);
    let pcm = decode_segment(&init, &first, &mut dec, &mut fmt, kind)?;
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
        kind,
        key,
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

/// The whole song, mono at 16 kHz (for speech recognition), fetched and decoded in one go.
pub fn decode_mono16k(api: &Api, track: &Track) -> Result<Vec<f32>> {
    let Hls { init_url, segs, key, .. } = playlist(api, track)?;
    let get = |u: &str| -> Result<Vec<u8>> { Ok(api.http.get(u).send()?.error_for_status()?.bytes()?.to_vec()) };
    let init = init_url.as_deref().map_or_else(|| Ok(Vec::new()), get)?;
    // A few at a time, in order.
    let mut bytes: Vec<Vec<u8>> = Vec::new();
    for chunk in segs.chunks(6) {
        let got: Vec<Result<Vec<u8>>> = std::thread::scope(|sc| {
            let hs: Vec<_> = chunk.iter().map(|u| sc.spawn(|| get(u))).collect();
            hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(anyhow::anyhow!("segment")))).collect()
        });
        for g in got {
            let g = g?;
            let i = bytes.len();
            bytes.push(match &key {
                Some(k) => k.open(i, &g).context("decrypt")?,
                None => g,
            });
        }
    }
    let mut dec: Option<Dec> = None;
    let mut fmt = (0u16, 0u32);
    let mut pcm = Vec::new();
    let kind = Kind::of(track, &init, bytes.first().map_or(&[][..], |b| b));
    for b in &bytes {
        pcm.extend(decode_segment(&init, b, &mut dec, &mut fmt, kind)?);
    }
    let (ch, rate) = (fmt.0.max(1) as usize, fmt.1.max(1) as f64);
    let mono: Vec<f32> = pcm.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    // Linear resampling is plenty for recognition.
    let step = rate / 16000.0;
    let n = (mono.len() as f64 / step) as usize;
    Ok((0..n)
        .map(|i| {
            let x = i as f64 * step;
            let k = x as usize;
            let f = (x - k as f64) as f32;
            let a = mono[k];
            let b = *mono.get(k + 1).unwrap_or(&a);
            a + (b - a) * f
        })
        .collect())
}

/// How a stream's segments are packed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Fragmented MP4 (AAC), with an init segment.
    Mp4,
    Mp3,
    /// MPEG-TS around ADTS AAC or MP3.
    Ts,
    /// Ogg Opus.
    Opus,
}

impl Kind {
    fn of(track: &Track, init: &[u8], first: &[u8]) -> Kind {
        if first.first() == Some(&0x47) && first.get(188) .is_none_or(|b| *b == 0x47) {
            Kind::Ts
        } else if track.mime.contains("opus") || first.starts_with(b"OggS") {
            Kind::Opus
        } else if init.is_empty() && !first.get(4..8).is_some_and(|b| b == b"ftyp" || b == b"moof" || b == b"styp") {
            Kind::Mp3
        } else {
            Kind::Mp4
        }
    }
}

/// The song's one decoder, so its state carries over between segments.
pub enum Dec {
    Sym(Box<dyn Decoder>),
    Opus(opus_decoder::OpusDecoder, u16),
}

/// An HLS stream: its segments, and the key when it's AES-128 encrypted.
struct Hls {
    init_url: Option<String>,
    segs: Vec<String>,
    durs: Vec<f64>,
    key: Option<Key>,
}

/// HLS's own AES-128 (not DRM): the key is served at a URL in the playlist.
pub struct Key {
    key: [u8; 16],
    iv: Option<[u8; 16]>,
    /// The first segment's sequence number (the IV when none is given).
    seq: u64,
}

impl Key {
    fn open(&self, i: usize, data: &[u8]) -> Option<Vec<u8>> {
        use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
        let iv = self.iv.unwrap_or_else(|| [0u8; 16].map_or_seq(self.seq + i as u64));
        let mut buf = data.to_vec();
        let n = cbc::Decryptor::<aes::Aes128>::new(&self.key.into(), &iv.into()).decrypt_padded_mut::<Pkcs7>(&mut buf).ok()?.len();
        buf.truncate(n);
        Some(buf)
    }
}

trait SeqIv {
    fn map_or_seq(self, n: u64) -> [u8; 16];
}
impl SeqIv for [u8; 16] {
    fn map_or_seq(mut self, n: u64) -> [u8; 16] {
        self[8..].copy_from_slice(&n.to_be_bytes());
        self
    }
}

/// The track's playlist: follows a master playlist to its first variant, and fetches the key.
fn playlist(api: &Api, track: &Track) -> Result<Hls> {
    let mut url = api.playlist_url(track)?;
    let mut m3u8 = api.http.get(&url).send()?.error_for_status()?.text()?;
    let abs = |base: &str, u: &str| reqwest::Url::parse(base).and_then(|b| b.join(u)).map(|u| u.to_string()).unwrap_or_else(|_| u.to_string());
    if m3u8.contains("#EXT-X-STREAM-INF")
        && let Some(v) = m3u8.lines().skip_while(|l| !l.starts_with("#EXT-X-STREAM-INF")).find(|l| !l.is_empty() && !l.starts_with('#'))
    {
        url = abs(&url, v);
        m3u8 = api.http.get(&url).send()?.error_for_status()?.text()?;
    }
    let init_url = regex::Regex::new(r#"#EXT-X-MAP:URI="([^"]+)""#)?.captures(&m3u8).map(|c| abs(&url, &c[1]));
    let seq = regex::Regex::new(r"#EXT-X-MEDIA-SEQUENCE:(\d+)")?.captures(&m3u8).and_then(|c| c[1].parse().ok()).unwrap_or(0);
    let key = match regex::Regex::new(r"#EXT-X-KEY:(.*)")?.captures(&m3u8) {
        Some(c) if !c[1].contains("METHOD=NONE") => {
            anyhow::ensure!(c[1].contains("METHOD=AES-128"), "{}", tl("保護された曲（DRM）です"));
            let ku = regex::Regex::new(r#"URI="([^"]+)""#)?.captures(&c[1]).map(|u| abs(&url, &u[1])).context("key uri")?;
            let iv = regex::Regex::new(r"IV=0[xX]([0-9a-fA-F]{32})")?.captures(&c[1]).map(|h| {
                let mut iv = [0u8; 16];
                for (k, b) in iv.iter_mut().enumerate() {
                    *b = u8::from_str_radix(&h[1][k * 2..k * 2 + 2], 16).unwrap_or(0);
                }
                iv
            });
            let k = api.http.get(&ku).send()?.error_for_status()?.bytes()?;
            anyhow::ensure!(k.len() == 16, "key length {}", k.len());
            let mut key = [0u8; 16];
            key.copy_from_slice(&k);
            Some(Key { key, iv, seq })
        }
        _ => None,
    };
    let (mut segs, mut durs, mut dur) = (Vec::new(), Vec::new(), 0.0);
    for l in m3u8.lines() {
        if let Some(d) = l.strip_prefix("#EXTINF:") {
            dur = d.split(',').next().and_then(|d| d.trim().parse().ok()).unwrap_or(0.0);
        } else if !l.is_empty() && !l.starts_with('#') {
            segs.push(abs(&url, l));
            durs.push(dur);
        }
    }
    Ok(Hls { init_url, segs, durs, key })
}

/// The audio inside MPEG-TS packets (the PES payloads of the first audio stream).
fn unwrap_ts(ts: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ts.len());
    let mut audio: Option<u16> = None;
    for p in ts.chunks_exact(188) {
        if p[0] != 0x47 {
            continue;
        }
        let start = p[1] & 0x40 != 0;
        let pid = u16::from(p[1] & 0x1f) << 8 | u16::from(p[2]);
        let afc = (p[3] >> 4) & 3;
        let mut o = 4;
        if afc & 2 != 0 {
            o += 1 + p[4] as usize;
        }
        if afc & 1 == 0 || o >= 188 {
            continue;
        }
        let mut pl = &p[o..];
        if start && pl.len() >= 9 && pl[..3] == [0, 0, 1] {
            let sid = pl[3];
            if audio.is_none() && (0xC0..=0xDF).contains(&sid) {
                audio = Some(pid);
            }
            if audio != Some(pid) {
                continue;
            }
            let h = 9 + pl[8] as usize;
            if h > pl.len() {
                continue;
            }
            pl = &pl[h..];
        } else if audio != Some(pid) {
            continue;
        }
        out.extend_from_slice(pl);
    }
    out
}

/// One media segment (with the init segment in front, for the reader), decoded with the
/// song's one decoder so its state carries over between segments (no clicks at the joins).
fn decode_segment(init: &[u8], seg: &[u8], dec: &mut Option<Dec>, fmt: &mut (u16, u32), kind: Kind) -> Result<Vec<f32>> {
    if kind == Kind::Opus {
        return decode_opus(init, seg, dec, fmt);
    }
    let (bytes, ext) = match kind {
        Kind::Ts => {
            let a = unwrap_ts(seg);
            // ADTS (AAC) starts FFF with layer 00; otherwise MPEG audio.
            let adts = a.len() > 1 && a[0] == 0xFF && a[1] & 0xF6 == 0xF0;
            (a, if adts { "aac" } else { "mp3" })
        }
        Kind::Mp3 => (seg.to_vec(), "mp3"),
        _ => ([init, seg].concat(), "mp4"),
    };
    let mss = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(ext);
    let mut format = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())?.format;
    let track = format.default_track().context(tl("トラックがありません"))?;
    let tid = track.id;
    if !matches!(dec, Some(Dec::Sym(_))) {
        *dec = Some(Dec::Sym(symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?));
    }
    let Some(Dec::Sym(dec)) = dec.as_mut() else { unreachable!() };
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

/// Ogg Opus: the head (in the first segment, or the init one) says the channels; always 48 kHz.
fn decode_opus(init: &[u8], seg: &[u8], dec: &mut Option<Dec>, fmt: &mut (u16, u32)) -> Result<Vec<f32>> {
    let bytes = [init, seg].concat();
    let mut r = ogg::PacketReader::new(Cursor::new(bytes));
    let mut out = Vec::new();
    let mut pcm = vec![0f32; 5760 * 2];
    loop {
        let pkt = match r.read_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                if out.is_empty() {
                    return Err(anyhow::anyhow!("ogg: {e}"));
                }
                break;
            }
        };
        let d = &pkt.data;
        if d.starts_with(b"OpusHead") {
            let ch = d.get(9).copied().unwrap_or(2).clamp(1, 2) as u16;
            if !matches!(dec, Some(Dec::Opus(_, c)) if *c == ch) {
                *dec = Some(Dec::Opus(opus_decoder::OpusDecoder::new(48_000, ch as usize).map_err(|e| anyhow::anyhow!("opus: {e:?}"))?, ch));
            }
            continue;
        }
        if d.starts_with(b"OpusTags") {
            continue;
        }
        if !matches!(dec, Some(Dec::Opus(..))) {
            *dec = Some(Dec::Opus(opus_decoder::OpusDecoder::new(48_000, 2).map_err(|e| anyhow::anyhow!("opus: {e:?}"))?, 2));
        }
        let Some(Dec::Opus(o, ch)) = dec.as_mut() else { unreachable!() };
        let n = o.decode_float(d, &mut pcm, false).map_err(|e| anyhow::anyhow!("opus: {e:?}"))?;
        out.extend_from_slice(&pcm[..n * *ch as usize]);
        *fmt = (*ch, 48_000);
    }
    Ok(out)
}

#[cfg(test)]
mod formats {
    #[test]
    fn aes_round_trip_with_sequence_iv() {
        use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
        let key = [7u8; 16];
        let mut iv = [0u8; 16];
        iv[8..].copy_from_slice(&12u64.to_be_bytes());
        let plain = b"hello segment data, longer than one block".to_vec();
        let mut buf = plain.clone();
        buf.resize(plain.len() + 16, 0);
        let enc = cbc::Encryptor::<aes::Aes128>::new(&key.into(), &iv.into()).encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len()).unwrap().to_vec();
        let k = super::Key { key, iv: None, seq: 10 };
        assert_eq!(k.open(2, &enc).unwrap(), plain);
        assert_ne!(k.open(1, &enc), Some(plain));
    }

    #[test]
    fn ts_gives_the_audio_payload() {
        let mut ts = Vec::new();
        // PAT-ish packet on pid 0 (ignored), then an audio PES on pid 0x101 over two packets.
        let mut p = vec![0x47, 0x40, 0x00, 0x10];
        p.resize(188, 0xAB);
        ts.extend(p);
        let mut p = vec![0x47, 0x41, 0x01, 0x10, 0, 0, 1, 0xC0, 0, 0, 0x80, 0x80, 5, 1, 2, 3, 4, 5];
        let body: Vec<u8> = (0..188 - p.len()).map(|i| i as u8).collect();
        p.extend(&body);
        ts.extend(p);
        let mut p = vec![0x47, 0x01, 0x01, 0x10];
        p.resize(188, 0xEE);
        ts.extend(p);
        let a = super::unwrap_ts(&ts);
        assert_eq!(&a[..body.len()], &body[..]);
        assert_eq!(a.len(), body.len() + 184);
    }
}

#[cfg(test)]
mod live {
    use std::sync::Arc;

    /// A Go+ track whose 30 s preview only comes as MP3.
    #[test]
    #[ignore]
    fn plays_an_mp3_only_preview() {
        let api = Arc::new(crate::api::Api::new().unwrap());
        let crate::api::Resolved::Track(t) = api.resolve("https://soundcloud.com/zeddy-williams/bow-bow-bow-1").unwrap() else { panic!("not a track") };
        assert!(t.transcoding.is_some(), "no stream picked");
        let song = super::load(api, &t).unwrap();
        assert!(song.rate > 0 && song.channels > 0);
        // Let the rest load, then check the whole preview decoded to sound.
        for _ in 0..100 {
            if song.done.load(std::sync::atomic::Ordering::Relaxed) { break; }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let secs = *song.starts.lock().unwrap().last().unwrap() as f64 / (song.rate as f64 * song.channels as f64);
        println!("{} Hz x{} ~{secs:.1}s, {} segments", song.rate, song.channels, song.count);
        assert!(secs > 20.0, "only {secs:.1}s");
        let w = song.win.lock().unwrap();
        assert!(w.buf.iter().any(|s| s.abs() > 0.01), "silent");
    }

    /// Every stream SoundCloud offers for a track that isn't DRM: each must decode to sound.
    /// SP_TRACK=<url> picks the track.
    #[test]
    #[ignore]
    fn every_format_plays() {
        let url = std::env::var("SP_TRACK").unwrap_or("https://soundcloud.com/forss/flickermood".into());
        let api = Arc::new(crate::api::Api::new().unwrap());
        let crate::api::Resolved::Track(t) = api.resolve(&url).unwrap() else { panic!("not a track") };
        let j = api.get(&format!("{}/tracks/{}", crate::api::API, t.id)).unwrap();
        let mut tried = 0;
        for x in j["media"]["transcodings"].as_array().unwrap() {
            let (proto, mime) = (x["format"]["protocol"].as_str().unwrap_or(""), x["format"]["mime_type"].as_str().unwrap_or(""));
            if proto.contains("ctr") || proto.contains("cbc") || proto == "progressive" || mime.contains("mpegurl") {
                println!("skip {proto} {mime}");
                continue;
            }
            let mut t = t.clone();
            t.transcoding = x["url"].as_str().map(String::from);
            t.mime = mime.into();
            match super::load(api.clone(), &t) {
                Ok(song) => {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    let w = song.win.lock().unwrap();
                    let loud = w.buf.iter().any(|s| s.abs() > 0.01);
                    println!("{proto} {mime}: {} Hz x{} {} samples loud={loud}", song.rate, song.channels, w.buf.len());
                    assert!(loud, "{proto} {mime} silent");
                }
                Err(e) => panic!("{proto} {mime}: {e:#}"),
            }
            tried += 1;
        }
        assert!(tried > 0);
    }
}

/// An output device to play on: its id, and the name Windows' sound settings show.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputDevice {
    pub id: String,
    pub name: String,
}

/// The connected output devices.
pub fn output_devices() -> Vec<OutputDevice> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let Ok(all) = rodio::cpal::default_host().output_devices() else { return Vec::new() };
    let mut out: Vec<OutputDevice> = all
        .filter_map(|d| {
            let id = d.id().ok()?.to_string();
            let desc = d.description().ok()?;
            // "Speakers (Realtek(R) Audio)" rather than just "Speakers".
            let name = desc.extended().first().cloned().unwrap_or_else(|| desc.name().to_owned());
            Some(OutputDevice { id, name })
        })
        .collect();
    out.dedup_by(|a, b| a.id == b.id);
    out
}
