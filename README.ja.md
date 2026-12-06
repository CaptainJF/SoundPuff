<p align="center"><img src="docs/banner.png" alt="SoundPuff" width="100%"></p>

<p align="center">
  <a href="README.md">English</a> | <b>日本語</b> | <a href="README.ko.md">한국어</a>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/github/v/release/CaptainJF/SoundPuff?color=ff5500&label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-333" alt="Platform">
  <img src="https://img.shields.io/badge/built%20with-Rust-b7410e?logo=rust" alt="Rust">
</p>

<p align="center">
  Rust（egui）で作った、軽量な Windows・macOS 向け SoundCloud デスクトップクライアントです。<br>
  <sub>非公式アプリで、SoundCloud とは関係ありません。</sub>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/badge/%E6%9C%80%E6%96%B0%E7%89%88%E3%82%92%E3%83%80%E3%82%A6%E3%83%B3%E3%83%AD%E3%83%BC%E3%83%89-ff5500?style=for-the-badge&logo=github&logoColor=white" alt="最新版をダウンロード" height="40"></a>
  <a href="https://github.com/CaptainJF/SoundPuff/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fcaptainjf.github.io%2FSoundPuff%2Fdownloads.json&style=for-the-badge&label=%E7%B7%8F%E3%83%80%E3%82%A6%E3%83%B3%E3%83%AD%E3%83%BC%E3%83%89%E6%95%B0&labelColor=1f1f1f&color=ff5500" alt="総ダウンロード数" height="40"></a>
</p>

<p align="center"><img src="docs/player.gif" alt="ビジュアライザー付きの再生画面" width="90%"></p>

## できること

| | |
|---|---|
| 🎨 **見た目** | テーマ（ライト／ダーク／デバイスに合わせる）、好きな背景（画像・GIF・動画・Wallpaper Engine） |
| 🎧 **再生** | ビジュアライザー、立体音響（3D）、スリープタイマー、ジャケットの横にコメントや歌詞 |
| 🎚️ **音** | 再生速度（スロー〜ナイトコア）、イコライザー（低音・ボーカル・高音など）、曲と曲のクロスフェード |
| 📻 **続けて再生** | キューの最後まで来たら、似た曲を自動で流す |
| 🌊 **波形** | SoundCloud 風の波形シークバーと、その時間の位置に出るコメント（オン・オフ可） |
| 🪟 **ミニプレイヤー** | 横長か正方形の小さなプレイヤー。常に手前に表示もできます |
| 🔗 **リンク** | 概要欄やコメントの @メンションとリンクを開ける（SoundCloud のリンクはアプリ内で） |
| ⬇️ **ダウンロード** | 曲をミュージックフォルダに保存 |
| 🎮 **Discord** | 再生中の曲を Discord のプロフィールに表示（Rich Presence） |
| 🌐 **言語** | 日本語／英語／韓国語の表示切り替え |
| 🔄 **アップデート** | GitHub Releases を確認して自動で更新（SHA-256 で照合） |
| 🪶 **軽い** | Rust 製のネイティブアプリで、ブラウザを内蔵していません |

<p align="center"><img src="docs/profile.png" alt="アーティストページ" width="90%"></p>

## 使い方動画

ダウンロードから基本の使い方まで、約40秒で紹介します（音声つき）。

https://github.com/user-attachments/assets/c531e0e2-8bde-4ed7-a8ac-f7371883e952

## インストール

**Windows（10/11）:** [Releases](https://github.com/CaptainJF/SoundPuff/releases/latest) から `SoundPuff-setup-<バージョン>.exe` をダウンロードして実行してください。
インストール不要で使いたい場合は `SoundPuff.zip` を展開して `SoundPuff.exe` を起動します。

> **「WindowsによってPCが保護されました」** と出たら、**「詳細情報」→「実行」** を押してください。有料のコード署名をしていないために出る表示です。ソースはすべて公開しており、`SHA256SUMS.txt` でダウンロードしたファイルを確認できます。

**macOS（11 以降、Apple シリコン・Intel 両対応）:** `SoundPuff-macos.zip` をダウンロードして展開し、`SoundPuff.app` をアプリケーションフォルダに移します。Apple の署名がないため、初回だけ右クリック →「開く」で起動してください。

> macOS 15 以降で「開けません」と出た場合は、**システム設定 →「プライバシーとセキュリティ」** を下までスクロールし、SoundPuff の横の **「このまま開く」** を押してください。

## ビルド

```
cargo build --release
iscc installer\SoundPuff.iss
```
