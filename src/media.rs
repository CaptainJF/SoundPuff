//! The keyboard's media keys (play/pause, next, previous) and the OS's media overlay, via
//! souvlaki: SMTC on Windows, Now Playing on macOS, MPRIS on Linux. As in ytm-rs.

use std::sync::mpsc::{Receiver, channel};

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};

pub enum Key {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
}

pub struct Media {
    controls: MediaControls,
    rx: Receiver<MediaControlEvent>,
    /// What the OS was last told: (track id, paused).
    sent: Option<(u64, bool)>,
}

impl Media {
    /// `hwnd`: the window, which Windows needs (0 elsewhere).
    pub fn new(hwnd: isize, ctx: egui::Context) -> Option<Self> {
        let hwnd = (hwnd != 0).then_some(hwnd as *mut std::ffi::c_void);
        #[cfg(windows)]
        hwnd?;
        let config = PlatformConfig { display_name: "SoundPuff", dbus_name: "soundpuff", hwnd };
        let mut controls = MediaControls::new(config).ok()?;
        let (tx, rx) = channel();
        controls
            .attach(move |ev| {
                let _ = tx.send(ev);
                ctx.request_repaint();
            })
            .ok()?;
        Some(Self { controls, rx, sent: None })
    }

    /// The keys pressed since the last frame.
    pub fn keys(&self) -> Vec<Key> {
        self.rx
            .try_iter()
            .filter_map(|e| match e {
                MediaControlEvent::Toggle => Some(Key::Toggle),
                MediaControlEvent::Play => Some(Key::Play),
                MediaControlEvent::Pause | MediaControlEvent::Stop => Some(Key::Pause),
                MediaControlEvent::Next => Some(Key::Next),
                MediaControlEvent::Previous => Some(Key::Prev),
                _ => None,
            })
            .collect()
    }

    /// Tells the OS what's playing, when that changed.
    pub fn show(&mut self, track: Option<&crate::api::Track>, paused: bool) {
        let now = track.map(|t| (t.id, paused));
        if now == self.sent {
            return;
        }
        if let Some(t) = track {
            if self.sent.map(|s| s.0) != Some(t.id) {
                let _ = self.controls.set_metadata(MediaMetadata {
                    title: Some(&t.title),
                    artist: Some(&t.artist),
                    cover_url: t.artwork.as_deref(),
                    duration: Some(std::time::Duration::from_millis(t.duration_ms)),
                    ..Default::default()
                });
            }
            let _ = self.controls.set_playback(if paused { MediaPlayback::Paused { progress: None } } else { MediaPlayback::Playing { progress: None } });
        } else {
            let _ = self.controls.set_playback(MediaPlayback::Stopped);
        }
        self.sent = now;
    }
}
