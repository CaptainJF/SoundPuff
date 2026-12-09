# SoundPuff Android 版 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 今の PC 版（eframe/egui）からコードを core／desktop／mobile に分け、Android 8+ arm64 で動く apk を作る。

**Architecture:** Cargo workspace にする。`soundpuff-core`（egui に依存しない部分＋テーマ・背景など egui の描画部品）、`soundpuff-desktop`（今のバイナリ）、`soundpuff-mobile`（cdylib、android-activity で起動）。Java は `android/` の Gradle プロジェクトにだけ置く（ログイン用 WebView、再生用のフォアグラウンドサービスと MediaSession）。Rust と Java は JNI でつなぐ。

**Tech Stack:** Rust（eframe 0.37 glow, android-activity, jni, rodio/cpal の AAudio, reqwest + rustls）、cargo-ndk、Gradle（AGP）、adb + MuMu Player。

**Spec:** `docs/superpowers/specs/2026-12-09-mobile-android-design.md`

## Global Constraints
- 対象: Android 8（minSdk 26）以降、ABI は arm64-v8a。MuMu で確かめるために x86_64 も作る（配布は arm64-v8a。MuMu 用は x86_64）。
- PC 版の挙動は変えない。どのタスクのあとでも `cargo build --release -p soundpuff-desktop` が通り、PC 版の起動・ログイン・再生が今と同じであること。
- 画面の文字は i18n（日本語・英語・韓国語）を通す。直接書かない。
- 押せる部分は最低 48dp。システムバーとノッチの分を空ける。
- 署名鍵・トークンはリポジトリに入れない。ログにも出さない。
- SDK・NDK・Gradle など、ダウンロードするものは D: に置く（例: `D:\android\sdk`）。
- ytm-rs のコードは写さない。
- コミットはユーザーに頼まれたときだけ（各タスクの「コミット」ステップは、ユーザーの許可がある場合だけ行う）。

## Review Focus
1. 通信が切れたとき・電車で電波が弱いとき: 再生は止まらずに次の読み込みを試し、画面はエラーを出しても固まらない。→ Task 5 にテストを入れる。
2. 画面回転・アプリが裏に回って戻ったとき（Activity の作り直し、GL コンテキストの消失）: 再生とキューを保ったまま、画面を作り直す。→ Task 4 と Task 9 の adb 確認に入れる。
3. 電話や他のアプリが音を出したとき（オーディオフォーカス）: 一時停止して、終われば必要なら再開する。→ Task 7。
4. トークンの期限切れ（401）: もう一度ログインする画面に戻す。クラッシュしない。→ Task 6。
5. ヘッドホンを抜いたとき（AUDIO_BECOMING_NOISY）: 一時停止する。→ Task 7。

---

### Task 1: Workspace に分ける（PC 版の挙動はそのまま）

**Files:**
- Create: `Cargo.toml`（workspace）, `crates/core/Cargo.toml`, `crates/desktop/Cargo.toml`
- Move: `src/{api,lyrics,i18n,themes,backdrop,background,emoji,icons,spatial,align}.rs` → `crates/core/src/`。`src/player.rs` の、デコードと再生エンジン部分も core に移す（出力デバイスの一覧は desktop に残す）。
- Move: `src/{main,login,media,discord,update,download,wallpaper,viz}.rs`, `build.rs`, `installer/`, `macos/` → `crates/desktop/`

**Interfaces:**
- Produces: crate `soundpuff_core` with `pub mod api; pub mod lyrics; pub mod i18n; pub mod themes; pub mod backdrop; pub mod player; …`。desktop は `use soundpuff_core::*` で今の名前のまま使う。
- core の Cargo features: `desktop`（今の reqwest default-tls）と `mobile`（`rustls-tls`）。

- [ ] Step 1: 移す前の確認用に、`cargo test` と `cargo build --release` が今通ることを確かめ、`target/release/soundpuff.exe` のサイズを記録する。
- [ ] Step 2: ファイルを移し、`mod` を `soundpuff_core::` の参照に置き換える。中身は書き換えない。
- [ ] Step 3: `cargo build --release -p soundpuff-desktop` と `cargo test --workspace` が通る。
- [ ] Step 4: PC 版を1回だけ起動して（二重起動しないよう、起動中なら終わらせてから）、ログイン済みのホーム表示と再生を確かめる。
- [ ] Step 5: core に `eframe`/`wry`/`tao`/`souvlaki`/`windows-sys`/`objc2` が入っていないことを `cargo tree -p soundpuff-core` で確かめる（egui は描画部品のために可）。
- [ ] Step 6: コミット（許可がある場合）。

### Task 2: 画面の状態と描画を分ける（ナビゲーションの core 化）

**Files:**
- Create: `crates/core/src/app_state.rs`（キュー、再生中の曲、いいね・プレイリスト・フォロー中・履歴の読み込み状態、テーマ設定）
- Modify: `crates/desktop/src/main.rs`（状態の持ち方を `AppState` に寄せる。描画コードは残す）
- Test: `crates/core/tests/app_state.rs`

**Interfaces:**
- Produces: `pub struct AppState`、`impl AppState { pub fn new(cfg: Config) -> Self; pub fn poll(&mut self) /* 裏の読み込み結果を受け取る */; pub fn play_queue(&mut self, tracks: Vec<Track>, start: usize); pub fn next(&mut self); pub fn prev(&mut self); pub fn toggle_shuffle(&mut self); pub fn cycle_repeat(&mut self) }`, `pub enum Repeat { Off, All, One }`。

- [ ] Step 1: テストを書く: `play_queue` で3曲入れて `next` を3回呼ぶと、`Repeat::All` なら先頭に戻り、`Repeat::Off` なら止まる。シャッフル中の `prev` は直前に鳴った曲に戻る。
- [ ] Step 2: 失敗することを確かめる（`cargo test -p soundpuff-core app_state`）。
- [ ] Step 3: `main.rs` のキュー処理を `AppState` に移す。PC 版の動きは同じにする。
- [ ] Step 4: テストが通る。PC 版のビルドが通る。
- [ ] Step 5: コミット。

### Task 3: Android のビルド環境と「空の画面」の apk

**Files:**
- Create: `crates/mobile/Cargo.toml`（`crate-type = ["cdylib"]`、`eframe` features `android-native-activity`）, `crates/mobile/src/lib.rs`（`#[no_mangle] fn android_main(app: AndroidApp)`）
- Create: `android/`（Gradle プロジェクト: `settings.gradle`, `app/build.gradle`, `AndroidManifest.xml`, `MainActivity.java extends NativeActivity`）
- Create: `scripts/android-build.ps1`（cargo-ndk → `android/app/src/main/jniLibs/` → `gradlew assembleDebug`）

- [ ] Step 1: D: に Android SDK コマンドラインツール、NDK、JDK 17 を入れる（`D:\android\`）。`cargo install cargo-ndk`、`rustup target add aarch64-linux-android x86_64-linux-android`。
- [ ] Step 2: `lib.rs` でテーマの背景色と「SoundPuff」の文字だけを出す。
- [ ] Step 3: `scripts/android-build.ps1 -Abi x86_64` で apk ができる。
- [ ] Step 4: `adb connect 127.0.0.1:7555`（MuMu）→ `adb install -r` → 起動 → `adb exec-out screencap -p` で文字が出ていることを確かめる。`adb logcat -s RustStdoutStderr` にパニックがない。
- [ ] Step 5: コミット。

### Task 4: スマホの画面の骨組み（下タブ・ミニ再生バー・全画面プレイヤー）

**Files:**
- Create: `crates/mobile/src/ui/{mod,nav,home,search,library,player_full,mini_bar,insets}.rs`
- Test: `crates/mobile/tests/nav.rs`

**Interfaces:**
- Produces: `pub enum Screen { Home, Search, Library, Playlist(u64), User(u64), Player }`、`pub struct Nav { stack: Vec<Screen> }`、`impl Nav { pub fn push(&mut self, s: Screen); pub fn back(&mut self) -> bool /* false ならアプリを閉じてよい */; pub fn tab(&mut self, s: Screen) }`。
- `insets::safe_area(app: &AndroidApp) -> egui::Margin`（`WindowInsets` を JNI で取る）。

- [ ] Step 1: テストを書く: タブを切り替えると stack はそのタブだけになる。`Player` を開いて `back` すると前の画面に戻る。Home だけのとき `back` は false。
- [ ] Step 2: 失敗することを確かめる。
- [ ] Step 3: `Nav` と各画面を作る。pixels_per_point = 端末の density。Android の戻るボタン（`KeyCode::Back`）を `Nav::back` につなぐ。
- [ ] Step 4: テストが通る。adb で起動し、タブ切り替え（`adb shell input tap`）、戻るボタン（`input keyevent 4`）、画面回転（`settings put system user_rotation 1`）でも固まらないことをスクショで確かめる。
- [ ] Step 5: コミット。

### Task 5: 通信（rustls）と、ホーム・検索・ライブラリの表示

**Files:**
- Modify: `crates/mobile/src/ui/{home,search,library}.rs`
- Test: `crates/core/tests/api_offline.rs`

- [ ] Step 1: テストを書く: 通信できない `Api`（存在しないホストを指す）で読み込むと、`Err` が返ってパニックしない。`AppState::poll` のあとも状態は `Failed` で、再読み込みできる。
- [ ] Step 2: 失敗することを確かめる → 直す → 通る。
- [ ] Step 3: ホーム（PC 版と同じ棚、ジャンル別トレンド、下までスクロールしたら自動読み込み）、検索（ソフトキーボードを出す）、ライブラリ（いいね／プレイリスト／フォロー中／履歴）を作る。ジャケットはスクロールで画面外になったら読み込みをやめる（軽さのため）。
- [ ] Step 4: adb で確かめる: 検索して結果が出る。機内モード（`adb shell cmd connectivity airplane-mode enable`）でもエラー表示だけで固まらない。
- [ ] Step 5: コミット。

### Task 6: ログイン（WebView）とトークンの保存

**Files:**
- Create: `android/app/src/main/java/.../LoginActivity.java`（WebView で `https://soundcloud.com/signin` を開き、`CookieManager.getCookie("https://soundcloud.com")` に空でない `oauth_token` が付いたら結果を返して閉じる）
- Create: `crates/mobile/src/jni_bridge.rs`（`start_login()`、`Java_..._onLoginResult(token: JString)`）
- Modify: `crates/core/src/api.rs` に `pub fn is_unauthorized(e: &anyhow::Error) -> bool`

- [ ] Step 1: テストを書く: 401 を返すモックの応答から `is_unauthorized` が true になる。
- [ ] Step 2: 失敗 → 実装 → 通る。
- [ ] Step 3: トークンはアプリ専用フォルダ（`getFilesDir()`）に保存し、ログに出さない。401 を受けたらログイン画面に戻す。ログアウトでは CookieManager も消す。
- [ ] Step 4: ユーザーに MuMu で1回ログインしてもらう（パスワードは Claude が入力しない）。ログイン後にライブラリが出ることを確かめる。
- [ ] Step 5: コミット。

### Task 7: バックグラウンド再生・通知・ロック画面

**Files:**
- Create: `android/.../PlaybackService.java`（フォアグラウンドサービス `mediaPlayback`、`MediaSessionCompat`、通知の 前へ／再生・一時停止／次へ、オーディオフォーカス、`ACTION_AUDIO_BECOMING_NOISY`）
- Modify: `crates/mobile/src/jni_bridge.rs`（`set_now_playing(title, artist, artwork_path, duration_ms, playing)`、`Java_..._onMediaButton(action: i32)`）
- Modify: core の `player` を AAudio 出力で使う（rodio/cpal の android 対応）

- [ ] Step 1: テストを書く（core）: `MediaAction::{Play,Pause,Next,Prev,Seek(ms)}` を `AppState::handle_media(a)` に渡すと、状態が正しく変わる。
- [ ] Step 2: 失敗 → 実装 → 通る。
- [ ] Step 3: Java 側を作り、Rust とつなぐ。フォーカスを失ったら一時停止、一時的な喪失から戻ったら再開。
- [ ] Step 4: adb で確かめる: 再生 → `input keyevent 26`（画面オフ）→ 30秒後も `dumpsys media_session` が PLAYING。通知から次の曲へ（`input keyevent 87`）。`dumpsys audio` でフォーカスを持っている。
- [ ] Step 5: コミット。

### Task 8: 全画面プレイヤー・同期歌詞・コメント（読むだけ）・テーマと流れる背景

**Files:**
- Modify: `crates/mobile/src/ui/player_full.rs`
- Modify: `crates/core/src/backdrop.rs`（GLES 3.0 / `#version 300 es` でも動くシェーダーにする。PC 側の見た目は変えない）

- [ ] Step 1: テストを書く（core）: `lyrics::line_at` を使う歌詞の表示位置の計算 `lyric_scroll_target(lines, pos) -> Option<usize>` が PC 版と同じ結果を返す。
- [ ] Step 2: 失敗 → 実装 → 通る。
- [ ] Step 3: 全画面プレイヤー（ジャケット、シークバー、シャッフル・リピート、いいね）、歌詞タブ、コメントタブ（読むだけ）、設定画面でテーマ9種と言語を選べるようにする。白っぽいジャケットのときの背景の暗さ調整も入れる。
- [ ] Step 4: adb で9テーマすべてのスクショを撮り、背景が動いていること（2枚の差）と、logcat に GL エラーがないことを確かめる。
- [ ] Step 5: コミット。

### Task 9: アップデート通知・署名付き release apk・PC 更新の追従手順

**Files:**
- Create: `crates/core/src/update_check.rs`（GitHub リリースの最新版と apk の URL を取る。PC 版の update.rs と共通にできる部分はここへ）
- Modify: `android/app/build.gradle`（release 署名は環境変数から読む）
- Modify: `CHANGELOG.md`（各項目に「スマホ：反映済み／対象外／未」の印。v0.1.21 の項目を設計書のとおりに印付け）
- Create: `docs/mobile-sync.md`（PC リリースのたびに「未」を一覧にして確認する手順）

- [ ] Step 1: テストを書く: リリース JSON の例から、`soundpuff-android-arm64.apk` の URL とバージョンを取り出し、今より新しいかを正しく判定する。
- [ ] Step 2: 失敗 → 実装 → 通る。
- [ ] Step 3: 新しい版があれば知らせ、押すとブラウザで apk のダウンロードを開く（インストールは Android の画面でユーザーが行う）。
- [ ] Step 4: 署名鍵を D: に作り（パスワードはユーザーが決める）、`assembleRelease` で arm64-v8a の apk を作る。サイズを記録する（目安 20MB 以下）。
- [ ] Step 5: 最後の確認: MuMu でアンインストール → インストール → ログイン → 再生 → 画面オフ → 回転 → アプリ切り替え、の流れを通す。PC 版も起動と再生を確かめる。
- [ ] Step 6: コミット（リリースはユーザーに頼まれたときだけ）。
