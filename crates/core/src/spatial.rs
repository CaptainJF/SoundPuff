//! Spatial sound for headphones: the song as if from speakers in a room in front of you.
//!
//! Each ear also hears the other speaker a moment later and duller (the head in the way),
//! the stereo image is opened up a little, and a handful of early reflections from the
//! walls give it a room. Turning it on or off glides over ~50 ms rather than clicking.

/// Long enough for the latest reflection at 192 kHz.
const RING: usize = 1 << 14;

/// Reflections: (seconds later, how loud, from the same side?).
const TAPS: [(f32, f32, bool); 6] = [
    (0.0071, 0.20, false),
    (0.0113, 0.17, true),
    (0.0167, 0.14, false),
    (0.0229, 0.11, true),
    (0.0311, 0.085, false),
    (0.0397, 0.065, true),
];

pub struct Spatial {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    /// How far in it is (0 off, 1 on), gliding toward the switch.
    mix: f32,
    step: f32,
    /// The other speaker's delay, in samples, and its low-pass.
    cross_d: usize,
    lp_a: f32,
    lp_l: f32,
    lp_r: f32,
    taps: Vec<(usize, f32, bool)>,
}

impl Spatial {
    pub fn new(rate: u32) -> Self {
        let rate_f = rate as f32;
        let at = |s: f32| ((s * rate_f) as usize).clamp(1, RING - 1);
        Self {
            l: vec![0.0; RING],
            r: vec![0.0; RING],
            w: 0,
            mix: 0.0,
            step: 1.0 / (0.05 * rate_f),
            cross_d: at(0.00027),
            lp_a: 1.0 - (-2.0 * std::f32::consts::PI * 700.0 / rate_f).exp(),
            lp_l: 0.0,
            lp_r: 0.0,
            taps: TAPS.iter().map(|&(s, g, same)| (at(s), g, same)).collect(),
        }
    }

    /// Runs over interleaved stereo frames in place.
    pub fn process(&mut self, on: bool, frames: &mut [f32]) {
        let target = if on { 1.0 } else { 0.0 };
        if !on && self.mix == 0.0 {
            // Keep the history going so switching on doesn't start from stale sound.
            for f in frames.chunks_exact(2) {
                self.push(f[0], f[1]);
            }
            return;
        }
        for f in frames.chunks_exact_mut(2) {
            let (l, r) = (f[0], f[1]);
            self.push(l, r);
            self.mix = if self.mix < target { (self.mix + self.step).min(1.0) } else { (self.mix - self.step).max(0.0) };
            let (wl, wr) = self.wet(l, r);
            f[0] = l + (wl - l) * self.mix;
            f[1] = r + (wr - r) * self.mix;
        }
    }

    fn push(&mut self, l: f32, r: f32) {
        self.w = (self.w + 1) & (RING - 1);
        self.l[self.w] = l;
        self.r[self.w] = r;
    }

    fn back(&self, d: usize) -> (f32, f32) {
        let i = (self.w + RING - d) & (RING - 1);
        (self.l[i], self.r[i])
    }

    fn wet(&mut self, l: f32, r: f32) -> (f32, f32) {
        // A little wider.
        let (mid, side) = ((l + r) * 0.5, (l - r) * 0.5 * 1.3);
        let (mut ol, mut or) = (mid + side, mid - side);
        // The other speaker, later and duller, at each ear.
        let (dl, dr) = self.back(self.cross_d);
        self.lp_l += self.lp_a * (dr - self.lp_l);
        self.lp_r += self.lp_a * (dl - self.lp_r);
        ol += self.lp_l * 0.42;
        or += self.lp_r * 0.42;
        // The room.
        for &(d, g, same) in &self.taps {
            let (bl, br) = self.back(d);
            if same {
                ol += bl * g;
                or += br * g;
            } else {
                ol += br * g;
                or += bl * g;
            }
        }
        // About as loud as without.
        (ol * 0.72, or * 0.72)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_passes_through() {
        let mut s = Spatial::new(48_000);
        let mut f: Vec<f32> = (0..2000).map(|i| (i as f32 * 0.01).sin()).collect();
        let orig = f.clone();
        s.process(false, &mut f);
        assert_eq!(f, orig);
    }

    #[test]
    fn on_changes_and_stays_bounded() {
        let mut s = Spatial::new(48_000);
        let mut f: Vec<f32> = (0..96_000).map(|i| if i % 2 == 0 { (i as f32 * 0.02).sin() * 0.9 } else { 0.0 }).collect();
        let orig = f.clone();
        s.process(true, &mut f);
        assert!(f != orig);
        // The silent right side now hears the left.
        assert!(f[90_001..].iter().step_by(2).any(|x| x.abs() > 0.05));
        assert!(f.iter().all(|x| x.abs() < 1.5));
    }
}
