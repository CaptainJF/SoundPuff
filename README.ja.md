# SoundPuff

[English](README.md) | **日本語**

Rust（egui）で作った、軽量な Windows 向け SoundCloud デスクトップクライアントです。
非公式アプリで、SoundCloud とは関係ありません。

- テーマ（ライト／ダーク／デバイスに合わせる）、日本語／英語の表示切り替え
- 好きな背景（画像・GIF・動画・Wallpaper Engine）
- ビジュアライザー、立体音響、スリープタイマー、ダウンロード
- アプリ内アップデート

## インストール

[Releases](https://github.com/CaptainJF/SoundPuff/releases) から `SoundPuff-setup-<バージョン>.exe` をダウンロードして実行してください。
インストール不要で使いたい場合は `SoundPuff.zip` を展開して `SoundPuff.exe` を起動します。

## ビルド

```
cargo build --release
iscc installer\SoundPuff.iss
```
