# SoundPuff

**English** | [日本語](README.ja.md)

A lightweight native SoundCloud desktop client for Windows and macOS, written in Rust (egui).
Unofficial — not affiliated with SoundCloud.

- Light / dark / match-device theme, Japanese / English UI
- Custom backgrounds (images, GIFs, videos, Wallpaper Engine)
- Visualizer, spatial audio, sleep timer, downloads
- In-app updates

## Install

**Windows:** download `SoundPuff-setup-<version>.exe` from [Releases](https://github.com/CaptainJF/SoundPuff/releases) and run it.
For a portable copy, unzip `SoundPuff.zip` and start `SoundPuff.exe`.

**macOS (11+, Apple silicon and Intel):** download `SoundPuff-macos.zip`, unzip it and move `SoundPuff.app` to Applications. The app isn't signed by Apple, so the first time right-click it and choose **Open**.

## Build

```
cargo build --release
iscc installer\SoundPuff.iss
```
