<p align="center"><img src="docs/banner.png" alt="SoundPuff" width="100%"></p>

<p align="center">
  <b>English</b> | <a href="README.ja.md">日本語</a> | <a href="README.ko.md">한국어</a>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/github/v/release/CaptainJF/SoundPuff?color=ff5500&label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-333" alt="Platform">
  <img src="https://img.shields.io/badge/built%20with-Rust-b7410e?logo=rust" alt="Rust">
</p>

<p align="center">
  A lightweight native SoundCloud desktop client for Windows and macOS, written in Rust (egui).<br>
  <sub>Unofficial — not affiliated with SoundCloud.</sub>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/badge/Download%20latest-ff5500?style=for-the-badge&logo=github&logoColor=white" alt="Download latest" height="40"></a>
  <a href="https://github.com/CaptainJF/SoundPuff/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fcaptainjf.github.io%2FSoundPuff%2Fdownloads.json&style=for-the-badge&label=Total%20downloads&labelColor=1f1f1f&color=ff5500" alt="Total downloads" height="40"></a>
</p>

<p align="center"><img src="docs/player.gif" alt="Now playing with the visualizer" width="90%"></p>

## Features

| | |
|---|---|
| 🎨 **Looks** | Light / dark / match-device theme, custom backgrounds (images, GIFs, videos, Wallpaper Engine) |
| 🎧 **Listening** | Visualizer, spatial audio (3D), sleep timer, comments and lyrics beside the artwork |
| 🎚️ **Sound** | Playback speed (slow to nightcore), equalizer presets (bass, vocal, treble…), crossfade between songs |
| 📻 **Keeps playing** | When the queue ends, similar songs carry on |
| 🌊 **Waveform** | A SoundCloud-style waveform seek bar with comments at their times (on or off) |
| 🪟 **Mini player** | A small wide or square player that can stay on top |
| 🔗 **Links** | @mentions and links in descriptions and comments open (SoundCloud ones inside the app) |
| ⬇️ **Downloads** | Save tracks to your Music folder |
| 🎮 **Discord** | Shows what you're playing on your Discord profile (Rich Presence) |
| 🌐 **Language** | English / Japanese / Korean UI |
| 🔄 **Updates** | Checks GitHub Releases and updates itself, verified by SHA-256 |
| 🪶 **Light** | Native Rust app — no browser engine inside |

<p align="center"><img src="docs/profile.png" alt="Artist page" width="90%"></p>

## How-to video

Download, install and the basics in 40 seconds (with narration).

https://github.com/user-attachments/assets/5c1717cc-eb27-4e09-8958-8314767ff66d

## Install

**Windows (10/11):** download `SoundPuff-setup-<version>.exe` from [Releases](https://github.com/CaptainJF/SoundPuff/releases/latest) and run it.
For a portable copy, unzip `SoundPuff.zip` and start `SoundPuff.exe`.

> If Windows shows **"Windows protected your PC"**, click **More info → Run anyway**. It appears because the app isn't code-signed (signing certificates cost money); the source is all here, and `SHA256SUMS.txt` lets you check the download.

**macOS (11+, Apple silicon and Intel):** download `SoundPuff-macos.zip`, unzip it and move `SoundPuff.app` to Applications. The app isn't signed by Apple, so the first time right-click it and choose **Open**.

> On macOS 15 or later, if it says the app can't be opened, go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to SoundPuff.

## Build

```
cargo build --release
iscc installer\SoundPuff.iss
```
