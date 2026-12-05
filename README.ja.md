# SoundPuff

[English](README.md) | **日本語**

Rust（egui）で作った、軽量な Windows・macOS 向け SoundCloud デスクトップクライアントです。
非公式アプリで、SoundCloud とは関係ありません。

- テーマ（ライト／ダーク／デバイスに合わせる）、日本語／英語の表示切り替え
- 好きな背景（画像・GIF・動画・Wallpaper Engine）
- ビジュアライザー、立体音響、スリープタイマー、ダウンロード
- アプリ内アップデート

## インストール

**Windows:** [Releases](https://github.com/CaptainJF/SoundPuff/releases) から `SoundPuff-setup-<バージョン>.exe` をダウンロードして実行してください。
インストール不要で使いたい場合は `SoundPuff.zip` を展開して `SoundPuff.exe` を起動します。

**macOS（11 以降、Apple シリコン・Intel 両対応）:** `SoundPuff-macos.zip` をダウンロードして展開し、`SoundPuff.app` をアプリケーションフォルダに移します。Apple の署名がないため、初回だけ右クリック →「開く」で起動してください。

## ビルド

```
cargo build --release
iscc installer\SoundPuff.iss
```
