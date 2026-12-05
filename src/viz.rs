//! The audio visualizer on Now playing: an FFT of what's playing right now, smoothed
//! into bands, drawn as one of a few styles (or not at all).

use crate::i18n::tl;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke};
use std::f32::consts::{PI, TAU};

/// Frames analysed each time (about 46 ms at 44.1 kHz).
pub const N: usize = 2048;
/// Bands, log-spaced from about 40 Hz to 16 kHz.
const BANDS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Off,
    Bars,
    Ring,
    Wave,
    Pulse,
}

impl Style {
    pub const ALL: [Style; 5] = [Style::Off, Style::Bars, Style::Ring, Style::Wave, Style::Pulse];
    pub fn label(self) -> &'static str {
        match self {
            Style::Off => tl("オフ"),
            Style::Bars => tl("バー"),
            Style::Ring => tl("リング"),
            Style::Wave => tl("波形"),
            Style::Pulse => tl("パルス"),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Style::Off => "off",
            Style::Bars => "bars",
            Style::Ring => "ring",
            Style::Wave => "wave",
            Style::Pulse => "pulse",
        }
    }
    pub fn from_key(k: &str) -> Style {
        Style::ALL.into_iter().find(|s| s.key() == k.trim()).unwrap_or(Style::Off)
    }
    /// The next one (V cycles through them).
    pub fn next(self) -> Style {
        let i = Style::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Style::ALL[(i + 1) % Style::ALL.len()]
    }
}

/// The smoothed analysis, kept between frames.
pub struct Viz {
    /// Each band, 0 to about 1 (rises fast, falls slowly).
    pub bands: Vec<f32>,
    /// Each band's peak cap (falls slower still).
    pub peaks: Vec<f32>,
    /// The waveform, 0-centred, for Wave.
    pub wave: Vec<f32>,
    /// Low end (kick) energy, 0 to 1, and a slowly moving average of it.
    pub bass: f32,
    bass_avg: f32,
    /// A hit: jumps when the bass rises well above its average, then fades.
    pub kick: f32,
    /// The Ring's slow turn.
    pub spin: f32,
    /// Auto gain: the loudest band lately, so quiet and loud songs both fill the range.
    gain: f32,
    window: Vec<f32>,
}

impl Default for Viz {
    fn default() -> Self {
        let window = (0..N).map(|i| 0.5 - 0.5 * (TAU * i as f32 / (N - 1) as f32).cos()).collect();
        Self { bands: vec![0.0; BANDS], peaks: vec![0.0; BANDS], wave: vec![0.0; 256], bass: 0.0, bass_avg: 0.0, kick: 0.0, spin: 0.0, gain: 0.3, window }
    }
}

impl Viz {
    /// Takes in the latest `N` samples (mono) at `rate`; `dt` is the time since the last call.
    /// `None` (paused, nothing loaded) lets everything fall back to rest.
    pub fn update(&mut self, samples: Option<&[f32]>, rate: u32, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let fall = (-dt * 7.0).exp();
        let peak_fall = dt * 0.6;
        let mut target = [0.0f32; BANDS];
        if let Some(x) = samples.filter(|x| x.len() >= N) {
            let mut re: Vec<f32> = x[x.len() - N..].iter().zip(&self.window).map(|(s, w)| s * w).collect();
            let mut im = vec![0.0; N];
            fft(&mut re, &mut im);
            let hz = rate as f32 / N as f32;
            let (lo, hi) = (40.0f32, 16000.0f32.min(rate as f32 / 2.0));
            for (b, t) in target.iter_mut().enumerate() {
                let f0 = lo * (hi / lo).powf(b as f32 / BANDS as f32);
                let f1 = lo * (hi / lo).powf((b + 1) as f32 / BANDS as f32);
                let (k0, k1) = ((f0 / hz) as usize, ((f1 / hz) as usize).max((f0 / hz) as usize + 1).min(N / 2));
                let mut m = 0.0f32;
                for k in k0..k1 {
                    m = m.max((re[k] * re[k] + im[k] * im[k]).sqrt());
                }
                // To dB, with a tilt up the highs (they're quieter), into 0..1.
                let db = 20.0 * (m / N as f32 * 4.0 + 1e-9).log10() + 6.0 * (b as f32 / BANDS as f32) * 2.0;
                *t = ((db + 62.0) / 56.0).clamp(0.0, 1.0);
            }
            // Auto gain: follow the loudest band up at once, down over a few seconds.
            let top = target.iter().cloned().fold(0.0f32, f32::max);
            self.gain = if top > self.gain { top } else { (self.gain - dt * 0.05).max(top).max(0.15) };
            let scale = 0.92 / self.gain;
            for t in target.iter_mut() {
                // Keep the floor near zero so quiet bands stay low.
                *t = ((*t * scale - 0.25) / 0.75).clamp(0.0, 1.0);
            }
            // The waveform: the last stretch, in 256 points.
            let tail = &x[x.len() - 1024..];
            for (i, w) in self.wave.iter_mut().enumerate() {
                let v = tail[i * 4];
                *w += (v - *w) * 0.6;
            }
        } else {
            for w in self.wave.iter_mut() {
                *w *= fall;
            }
        }
        for b in 0..BANDS {
            let v = &mut self.bands[b];
            *v = if target[b] > *v { *v + (target[b] - *v) * 0.6 } else { target[b] + (*v - target[b]) * fall };
            let p = &mut self.peaks[b];
            *p = (*p - peak_fall).max(*v);
        }
        let bass = self.bands[..8].iter().sum::<f32>() / 8.0;
        self.bass = bass;
        self.bass_avg += (bass - self.bass_avg) * (dt * 2.0).min(1.0);
        if bass > self.bass_avg + 0.08 && bass > 0.35 {
            self.kick = self.kick.max(((bass - self.bass_avg) * 5.0).min(1.0));
        }
        self.kick *= (-dt * 5.0).exp();
        self.spin += dt * (0.08 + self.bass * 0.25);
    }

    /// At rest (nothing left to animate).
    pub fn still(&self) -> bool {
        self.bands.iter().chain(&self.peaks).all(|v| *v < 0.005) && self.kick < 0.005
    }

    /// Behind the cover: Ring and Pulse.
    pub fn draw_behind(&self, p: &egui::Painter, style: Style, art: Rect, accent: (Color32, Color32)) {
        match style {
            Style::Ring => self.ring(p, art, accent),
            Style::Pulse => self.pulse(p, art, accent),
            _ => {}
        }
    }

    /// Over the backdrop, under the text: Bars and Wave.
    pub fn draw_area(&self, p: &egui::Painter, style: Style, area: Rect, accent: (Color32, Color32)) {
        match style {
            Style::Bars => self.bars(p, area, accent),
            Style::Wave => self.wave_line(p, area, accent),
            _ => {}
        }
    }

    /// Bars along the bottom, mirrored from the middle (lows in the middle), with peak caps.
    fn bars(&self, p: &egui::Painter, area: Rect, accent: (Color32, Color32)) {
        let (accent, hi) = accent;
        let h = area.height() * 0.42;
        let base = area.bottom();
        let n = BANDS * 2;
        let step = area.width() / n as f32;
        let w = (step * 0.62).max(1.5);
        for i in 0..n {
            let b = if i < BANDS { BANDS - 1 - i } else { i - BANDS };
            let v = self.bands[b];
            let x = area.left() + step * (i as f32 + 0.5);
            let bh = (v.powf(1.4) * h).max(2.0);
            let r = Rect::from_min_max(pos2(x - w / 2.0, base - bh), pos2(x + w / 2.0, base));
            // A gradient: the accent at the bottom to white-ish at the top.
            let top = mix(accent, hi, 0.35 + 0.5 * v).gamma_multiply(0.55 + 0.35 * v);
            let bot = accent.gamma_multiply(0.18);
            p.add(gradient_rect(r, top, bot));
            let pk = base - (self.peaks[b].powf(1.4) * h).max(2.0) - 4.0;
            p.rect_filled(Rect::from_min_size(pos2(x - w / 2.0, pk), vec2(w, 2.0)), 1, mix(hi, Color32::WHITE, 0.4).gamma_multiply(0.7));
        }
    }

    /// Bars standing out from the cover's edge all round, turning slowly.
    fn ring(&self, p: &egui::Painter, art: Rect, accent: (Color32, Color32)) {
        let (accent, hi) = accent;
        let c = art.center();
        let r0 = art.width() * 0.5 * std::f32::consts::SQRT_2 * 0.78 + 8.0 + self.kick * 6.0;
        let len = art.width() * 0.26;
        let n = 120;
        for i in 0..n {
            // Each half goes low to high, so the two sides mirror.
            let u = i as f32 / n as f32;
            let half = if u < 0.5 { u * 2.0 } else { (1.0 - u) * 2.0 };
            let b = ((half * (BANDS - 1) as f32) as usize).min(BANDS - 1);
            let v = self.bands[b];
            let a = TAU * u - PI / 2.0 + self.spin;
            let d = vec2(a.cos(), a.sin());
            let from = c + d * r0;
            let to = c + d * (r0 + 4.0 + v.powf(1.3) * len);
            let col = mix(accent, hi, 0.15 + 0.7 * v).gamma_multiply(0.6 + 0.4 * v);
            p.line_segment([from, to], Stroke::new(4.0, col));
        }
    }

    /// The waveform across the middle, drawn twice (a soft glow and a bright line).
    fn wave_line(&self, p: &egui::Painter, area: Rect, accent: (Color32, Color32)) {
        let (accent, hi) = accent;
        let cy = area.center().y;
        let amp = area.height() * 0.22;
        let n = self.wave.len();
        let pts: Vec<Pos2> = (0..n)
            .map(|i| {
                let u = i as f32 / (n - 1) as f32;
                // Taper at the ends so it fades in from the edges.
                let taper = (PI * u).sin().powf(0.6);
                pos2(area.left() + area.width() * u, cy - self.wave[i].clamp(-1.0, 1.0) * amp * 2.2 * taper)
            })
            .collect();
        let glow = 0.35 + self.bass * 0.5;
        p.add(Shape::line(pts.clone(), Stroke::new(9.0, accent.gamma_multiply(0.12 * glow + 0.04))));
        p.add(Shape::line(pts.clone(), Stroke::new(4.0, accent.gamma_multiply(0.35 * glow + 0.1))));
        p.add(Shape::line(pts, Stroke::new(1.6, mix(hi, Color32::WHITE, 0.5).gamma_multiply(0.9))));
    }

    /// A glow behind the cover that swells with the bass and flashes a ring on a kick.
    fn pulse(&self, p: &egui::Painter, art: Rect, accent: (Color32, Color32)) {
        let (accent, hi) = accent;
        let c = art.center();
        let half = art.width() * 0.5;
        let grow = self.bass * 0.18 + self.kick * 0.12;
        // Soft glow: rounded rects, larger and fainter.
        for k in 0..32 {
            let t = k as f32 / 31.0;
            let e = half * (0.02 + t * (0.34 + grow));
            let r = art.expand(e);
            let a = (1.0 - t).powi(3) * (0.08 + self.bass * 0.17);
            p.rect_filled(r, (8.0 + e) as u8, accent.gamma_multiply(a));
        }
        // The kick's ring, going outward as it fades.
        if self.kick > 0.02 {
            let e = half * (0.12 + (1.0 - self.kick) * 0.45);
            p.rect_stroke(art.expand(e), (8.0 + e) as u8, Stroke::new(2.0 + 3.0 * self.kick, mix(hi, Color32::WHITE, 0.3).gamma_multiply(0.6 * self.kick)), egui::StrokeKind::Middle);
        }
        let _ = c;
    }
}

/// The cover's colours for the visualizer: the strongest hue (weighted by how vivid and
/// bright each pixel is) as the main colour, and the next strongest, or a lighter main,
/// as the highlight. Both lifted so they glow on the dark backdrop.
pub fn palette(px: impl Iterator<Item = [u8; 4]>) -> (Color32, Color32) {
    const BINS: usize = 24;
    let mut w = [0.0f32; BINS];
    let mut sum = [[0.0f32; 3]; BINS];
    for [r, g, b, _] in px {
        let (h, s, val) = hsv(r, g, b);
        let wt = s * s * val;
        if wt < 0.02 {
            continue;
        }
        let k = ((h / 360.0 * BINS as f32) as usize).min(BINS - 1);
        w[k] += wt;
        for (i, c) in [r, g, b].into_iter().enumerate() {
            sum[k][i] += c as f32 * wt;
        }
    }
    // Neighbouring bins count together (a hue split across a border isn't weaker).
    let score = |k: usize| w[k] + 0.5 * (w[(k + 1) % BINS] + w[(k + BINS - 1) % BINS]);
    let colour = |k: usize| Color32::from_rgb((sum[k][0] / w[k]) as u8, (sum[k][1] / w[k]) as u8, (sum[k][2] / w[k]) as u8);
    let total: f32 = w.iter().sum();
    if total < 1.0 {
        // Black and white (or near): a soft white, and a grey-blue highlight.
        return (Color32::from_rgb(235, 235, 240), Color32::from_rgb(170, 185, 215));
    }
    let main = (0..BINS).filter(|k| w[*k] > 0.0).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap();
    // The second: a different hue (at least 3 bins away) with real weight.
    let far = |k: usize| {
        let d = (k as i32 - main as i32).rem_euclid(BINS as i32);
        d.min(BINS as i32 - d) >= 3
    };
    let second = (0..BINS).filter(|k| w[*k] > 0.0 && far(*k)).max_by(|a, b| score(*a).total_cmp(&score(*b))).filter(|k| score(*k) > score(main) * 0.18);
    let a = lift(colour(main), 0.95, 0.6);
    let b = match second {
        Some(k) => lift(colour(k), 1.0, 0.5),
        None => mix(a, Color32::WHITE, 0.55),
    };
    (a, b)
}

fn hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

/// The colour brought to value `v` and at least saturation `s` (same hue).
fn lift(c: Color32, v: f32, s: f32) -> Color32 {
    let (h, sat, _) = hsv(c.r(), c.g(), c.b());
    let sat = sat.max(s);
    let cc = v * sat;
    let x = cc * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - cc;
    let (r, g, b) = match (h / 60.0) as i32 {
        0 => (cc, x, 0.0),
        1 => (x, cc, 0.0),
        2 => (0.0, cc, x),
        3 => (0.0, x, cc),
        4 => (x, 0.0, cc),
        _ => (cc, 0.0, x),
    };
    Color32::from_rgb(((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}

/// Eases one colour toward another (for a new song's colours fading in).
pub fn approach(from: Color32, to: Color32, t: f32) -> Color32 {
    mix(from, to, t)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn gradient_rect(r: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bottom);
    m.colored_vertex(r.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// In-place radix-2 FFT (length a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -TAU / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sine_lights_its_band() {
        let rate = 44100;
        let x: Vec<f32> = (0..N).map(|i| (TAU * 1000.0 * i as f32 / rate as f32).sin() * 0.5).collect();
        let mut v = Viz::default();
        for _ in 0..10 {
            v.update(Some(&x), rate, 0.016);
        }
        let top = (0..BANDS).max_by(|a, b| v.bands[*a].total_cmp(&v.bands[*b])).unwrap();
        let f = 40.0 * (16000.0f32 / 40.0).powf(top as f32 / BANDS as f32);
        assert!((700.0..1300.0).contains(&f), "band {top} at {f} Hz");
        assert!(v.bands[top] > 0.5);
        assert!(v.bands[2] < 0.3);
    }
    #[test]
    fn palette_finds_the_cover_colour() {
        // Mostly dark blue with some red: blue main, red highlight.
        let px = (0..1000).map(|i| if i % 5 == 0 { [200, 30, 30, 255] } else { [20, 40, 160, 255] });
        let (a, b) = palette(px);
        assert!(a.b() > a.r() && a.b() > a.g(), "{a:?}");
        assert!(b.r() > b.b(), "{b:?}");
        // Grey: no hue at all.
        let (a, _) = palette((0..100).map(|_| [128, 128, 128, 255]));
        assert!(a.r() > 200 && a.g() > 200);
    }
    #[test]
    fn silence_rests() {
        let mut v = Viz::default();
        for _ in 0..200 {
            v.update(None, 44100, 0.05);
        }
        assert!(v.still());
    }
}
