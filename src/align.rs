//! Timing pasted lyrics automatically: whisper.cpp (run as its own program, fetched on first
//! use) hears the song with a time per token, and the heard text is lined up with the lyrics
//! character by character, so each line gets the time its first matched character was sung.
//! A draft to correct by hand, not a finished timing.

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(not(target_os = "macos"))]
const ENGINE: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
const MODEL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin";

fn dir() -> PathBuf {
    crate::cache_root().join("whisper")
}

/// Fetches `url` to `to`, reporting how far it got (0 to 1).
fn download(http: &reqwest::blocking::Client, url: &str, to: &Path, progress: &dyn Fn(f32)) -> Result<()> {
    let mut r = http.get(url).timeout(std::time::Duration::from_secs(3600)).send()?.error_for_status()?;
    let total = r.content_length().unwrap_or(0).max(1) as f32;
    let part = to.with_extension("part");
    let mut f = std::fs::File::create(&part)?;
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0usize;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])?;
        got += n;
        progress(got as f32 / total);
    }
    drop(f);
    std::fs::rename(&part, to)?;
    Ok(())
}

/// whisper.cpp and its model, fetched the first time (about 500 MB in all).
fn ensure(http: &reqwest::blocking::Client, say: &dyn Fn(String)) -> Result<(PathBuf, PathBuf)> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    let exe = engine(http, &d, say)?;
    let model = d.join("ggml-small.bin");
    if !model.exists() {
        download(http, MODEL, &model, &|p| say(format!("{} {:.0}%", crate::i18n::tl("認識モデルをダウンロード中…"), p * 100.0)))?;
    }
    Ok((exe, model))
}

/// macOS: whisper.cpp publishes no Mac build, so Homebrew's (`brew install whisper-cpp`, built
/// with Metal) is used. An app opened from Finder doesn't get the shell's PATH, so the usual
/// Homebrew places are looked at as well.
#[cfg(target_os = "macos")]
fn engine(_http: &reqwest::blocking::Client, _d: &Path, _say: &dyn Fn(String)) -> Result<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    dirs.into_iter()
        .map(|d| d.join("whisper-cli"))
        .find(|p| p.is_file())
        .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::tl("認識エンジン whisper-cpp が見つかりません。ターミナルで「brew install whisper-cpp」を実行してから、もう一度試してください（Homebrew は https://brew.sh から入れられます）")))
}

/// Windows: the official build, fetched the first time.
#[cfg(not(target_os = "macos"))]
fn engine(http: &reqwest::blocking::Client, d: &Path, say: &dyn Fn(String)) -> Result<PathBuf> {
    let exe = d.join("whisper-cli.exe");
    if !exe.exists() {
        let zip_path = d.join("engine.zip");
        download(http, ENGINE, &zip_path, &|p| say(format!("{} {:.0}%", crate::i18n::tl("認識エンジンをダウンロード中…"), p * 100.0)))?;
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
        for i in 0..z.len() {
            let mut e = z.by_index(i)?;
            let Some(name) = e.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())) else { continue };
            let lower = name.to_ascii_lowercase();
            if lower == "whisper-cli.exe" || lower.ends_with(".dll") {
                let mut out = std::fs::File::create(d.join(&name))?;
                std::io::copy(&mut e, &mut out)?;
            }
        }
        let _ = std::fs::remove_file(&zip_path);
    }
    Ok(exe)
}

fn write_wav(path: &Path, pcm: &[f32]) -> Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data = (pcm.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&16000u32.to_le_bytes())?;
    f.write_all(&32000u32.to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data.to_le_bytes())?;
    for s in pcm {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    Ok(())
}

/// The heard characters with the time each was sung, from whisper.cpp's full JSON. Its token
/// texts are raw bytes that can split a character, so they're joined before decoding.
fn heard(json: &[u8]) -> Vec<(char, f64)> {
    let re = regex::bytes::Regex::new(r#"(?s-u)"text": "((?:[^"\\]|\\.)*)",\s*"timestamps".*?"offsets": \{\s*"from": (\d+).*?"t_dtw": (-?\d+)"#).expect("regex");
    let mut out = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    for c in re.captures_iter(json) {
        let text = &c[1];
        if text.starts_with(b"[_") {
            continue;
        }
        let num = |m: &[u8]| std::str::from_utf8(m).ok().and_then(|s| s.parse::<i64>().ok()).unwrap_or(-1);
        let dtw = num(&c[3]);
        let t = if dtw >= 0 { dtw as f64 / 100.0 } else { num(&c[2]) as f64 / 1000.0 };
        pending.extend_from_slice(text);
        // Decode as much as is complete; keep a split character for the next token.
        let valid = match std::str::from_utf8(&pending) {
            Ok(s) => s.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => {
                pending.clear();
                continue;
            }
        };
        let s = String::from_utf8_lossy(&pending[..valid]).to_string();
        out.extend(norm(&s).map(|ch| (ch, t)));
        pending.drain(..valid);
    }
    out
}

fn norm(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric())
}

/// Each line's start, lining the lyrics up with what was heard (Needleman-Wunsch, so a chorus
/// sung twice can't pull lines out of order). Lines with nothing matched sit between neighbours.
pub fn line_times(lines: &[String], heard: &[(char, f64)], secs: f64) -> Vec<f64> {
    let mut lc: Vec<(char, usize, usize)> = Vec::new(); // char, line, place in line
    for (i, l) in lines.iter().enumerate() {
        for (k, ch) in norm(l).enumerate() {
            lc.push((ch, i, k));
        }
    }
    let (n, m) = (lc.len(), heard.len());
    let w = m + 1;
    let mut s = vec![0i32; (n + 1) * w];
    let gap = -1;
    let sc = |a: char, b: char| if a == b { 2 } else { -1 };
    for i in 1..=n {
        s[i * w] = i as i32 * gap;
    }
    for j in 1..=m {
        s[j] = j as i32 * gap;
    }
    for i in 1..=n {
        for j in 1..=m {
            let d = s[(i - 1) * w + j - 1] + sc(lc[i - 1].0, heard[j - 1].0);
            s[i * w + j] = d.max(s[(i - 1) * w + j] + gap).max(s[i * w + j - 1] + gap);
        }
    }
    let mut at: Vec<Option<f64>> = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        let here = s[i * w + j];
        if here == s[(i - 1) * w + j - 1] + sc(lc[i - 1].0, heard[j - 1].0) {
            if lc[i - 1].0 == heard[j - 1].0 {
                at[i - 1] = Some(heard[j - 1].1);
            }
            i -= 1;
            j -= 1;
        } else if here == s[(i - 1) * w + j] + gap {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    // A line starts a little before its first matched character (~0.12 s a character); the
    // recogniser's times run a touch late.
    let mut est: Vec<Option<f64>> = vec![None; lines.len()];
    for (k, &(_, li, place)) in lc.iter().enumerate() {
        if est[li].is_none()
            && let Some(t) = at[k]
        {
            est[li] = Some((t - 0.12 * place as f64 - 0.7).max(0.0));
        }
    }
    // Keep them in order; fill the unmatched between neighbours.
    let mut last = 0.0f64;
    for e in est.iter_mut() {
        if let Some(t) = e {
            if *t < last {
                *e = None;
            } else {
                last = *t;
            }
        }
    }
    (0..lines.len())
        .map(|i| {
            est[i].unwrap_or_else(|| {
                let (ni, b) = (i + 1..lines.len()).find_map(|j| est[j].map(|t| (j, t))).unwrap_or((lines.len(), secs));
                // Lines before the first heard one: just ahead of it (~3 s a line), not at 0:00.
                let Some((pi, a)) = (0..i).rev().find_map(|j| est[j].map(|t| (j, t))) else {
                    return (b - 3.0 * (ni - i) as f64).max(0.0);
                };
                let span = (ni - pi).max(1) as f64;
                a + (b - a) * (i - pi) as f64 / span
            })
        })
        .collect()
}

/// The whole job: fetch what's missing, hear the song, time the lines.
pub fn run(api: &crate::api::Api, track: &crate::api::Track, lines: &[String], say: &dyn Fn(String)) -> Result<Vec<f64>> {
    let (exe, model) = ensure(&api.http, say)?;
    say(crate::i18n::tl("曲を読み込んでいます…").into());
    let pcm = crate::player::decode_mono16k(api, track)?;
    let d = dir();
    let wav = d.join("song.wav");
    write_wav(&wav, &pcm)?;
    say(crate::i18n::tl("歌声を聞き取っています…（1〜3分）").into());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).to_string();
    let out = d.join("heard");
    let mut cmd = std::process::Command::new(&exe);
    cmd.current_dir(&d)
        .args(["-m"])
        .arg(&model)
        .arg("-f")
        .arg(&wav)
        .args(["-l", "auto", "-t", &threads, "-ojf", "-dtw", "small", "-np", "-of"])
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let st = cmd.status().context("whisper-cli")?;
    anyhow::ensure!(st.success(), "whisper-cli: {st}");
    let json = std::fs::read(out.with_extension("json"))?;
    let _ = std::fs::remove_file(&wav);
    let h = heard(&json);
    anyhow::ensure!(!h.is_empty(), "nothing heard");
    Ok(line_times(lines, &h, track.duration_ms as f64 / 1000.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_up_in_order() {
        let lines = vec!["あいう".to_string(), "かきく".to_string(), "あいう".to_string()];
        let heard: Vec<(char, f64)> = "あいうかきくあいう".chars().enumerate().map(|(i, c)| (c, 1.0 + i as f64)).collect();
        let t = super::line_times(&lines, &heard, 20.0);
        assert!(t[0] < t[1] && t[1] < t[2], "{t:?}");
        assert!((t[2] - (7.0 - 0.7)).abs() < 0.01, "{t:?}");
    }

    #[test]
    fn joins_split_characters() {
        // 君 = E5 90 9B, split across two tokens.
        let json = b"{\"text\": \"\xE5\x90\", \"timestamps\": {}, \"offsets\": {\"from\": 1000, \"to\": 1200}, \"id\": 1, \"p\": 0.9, \"t_dtw\": 110},\n{\"text\": \"\x9B\", \"timestamps\": {}, \"offsets\": {\"from\": 1200, \"to\": 1300}, \"id\": 2, \"p\": 0.9, \"t_dtw\": 125}";
        let h = super::heard(json);
        assert_eq!(h, vec![('君', 1.25)]);
    }
}

#[cfg(test)]
mod real {
    /// SP_ALIGN_DIR: a folder with whisper.cpp's out.json, manual.json and rest.txt.
    #[test]
    #[ignore]
    fn against_hand_timing() {
        let d = std::path::PathBuf::from(std::env::var("SP_ALIGN_DIR").unwrap());
        let man: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(d.join("manual.json")).unwrap()).unwrap();
        let mut lines: Vec<String> = man["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        lines.extend(std::fs::read_to_string(d.join("rest.txt")).unwrap().lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from));
        let h = super::heard(&std::fs::read(d.join("out.json")).unwrap());
        let t = super::line_times(&lines, &h, 165.0);
        let errs: Vec<f64> = man["times"].as_array().unwrap().iter().enumerate().map(|(i, v)| t[i] - v.as_f64().unwrap()).collect();
        let mean = errs.iter().map(|e| e.abs()).sum::<f64>() / errs.len() as f64;
        println!("heard {} chars; mean {mean:.2}s; {:?}", h.len(), errs.iter().map(|e| format!("{e:+.1}")).collect::<Vec<_>>());
        assert!(mean < 0.8);
    }
}
