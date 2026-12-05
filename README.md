# SoundPuff

**English** | [日本語](README.ja.md)

A lightweight native SoundCloud desktop client for Windows, written in Rust (egui).
Unofficial — not affiliated with SoundCloud.

- Light / dark / match-device theme, Japanese / English UI
- Custom backgrounds (images, GIFs, videos, Wallpaper Engine)
- Visualizer, spatial audio, sleep timer, downloads
- In-app updates

## Install

Download `SoundPuff-setup-<version>.exe` from [Releases](https://github.com/CaptainJF/SoundPuff/releases) and run it.
For a portable copy, unzip `SoundPuff.zip` and start `SoundPuff.exe`.

## Build

```
cargo build --release
iscc installer\SoundPuff.iss
```
