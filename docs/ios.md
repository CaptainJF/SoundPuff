# SoundPuff iOS 版の作り方と入れ方

iOS 版は Xcode プロジェクトを使わず、Rust だけで作ります。画面は Android と同じ `crates/mobile`
（egui）で、iOS では wgpu（Metal）で描きます。iOS にしか無い部分（ログイン用の WebView、
バックグラウンド再生、ロック画面の操作、文字入力のダイアログ）は `crates/mobile/src/ios.rs` に
objc2 で書いてあり、`cfg(target_os = "ios")` のときだけ使われます。

## 必要なもの（Mac）

- Xcode（App Store から入れて一度起動し、規約に同意しておく）
- Rust（rustup）と iOS 用ターゲット

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

## シミュレーターで動かす

```bash
scripts/ios-build.sh sim
```

シミュレーター用の `.app` を作り、iPhone 17 Pro のシミュレーターを起動して入れ、立ち上げます。
別の機種にするときは `SIM="iPhone Air" scripts/ios-build.sh sim` のように指定します。

## 実機の iPhone に入れる（無料の Apple ID、7日ごとに入れ直し）

有料の開発者登録はしません。無料の Apple ID で署名したアプリは **7日で起動できなくなる** ので、
そのたびに入れ直します（ログインやキャッシュは消えません）。

### 1. ipa を作る

```bash
scripts/ios-build.sh ipa
```

`target/ios/ipa/SoundPuff.ipa`（署名なし）ができます。

### 2. 自分の Apple ID で署名して入れる

署名と転送は **Sideloadly**（無料、Mac/Windows）で行うのがいちばん簡単です。

1. https://sideloadly.io から Sideloadly を入れる。
2. iPhone を USB で Mac につなぎ、iPhone 側で「このコンピュータを信頼」を選ぶ。
3. Sideloadly に `SoundPuff.ipa` をドラッグし、Apple ID 欄に自分の Apple ID を入れて Start。
   パスワードや 2 段階認証のコードは、自分で Sideloadly の画面に入れてください。
   （Apple ID は普段使いと別のものを作って使うのも安全です。）
4. 初回だけ iPhone で次の 2 つを行う。
   - 設定 → プライバシーとセキュリティ → **デベロッパモード** をオン（再起動あり）
   - 設定 → 一般 → **VPN とデバイス管理** → 自分の Apple ID の項目 → 「信頼」
5. ホーム画面の SoundPuff を開く。

7日たって開けなくなったら、3. をもう一度行います（Sideloadly の「自動更新」を使うと、
同じ Wi-Fi にいる間に自動で入れ直してくれます）。

**AltStore** を使う方法もあります（https://altstore.io 。AltServer を Mac で動かし、
iPhone の AltStore から ipa を入れる。同じ Wi-Fi なら 7日ごとの更新を自動で行う）。

### 無料 Apple ID の決まり

- 同時に入れておけるアプリは 3 つまで、1 週間に作れるアプリ ID は 10 個まで。
- バンドル ID が他の人と重なると署名できません。そのときは
  `BUNDLE_ID=io.github.<自分の名前>.soundpuff scripts/ios-build.sh ipa` で変えて作り直します
  （Sideloadly は自動で ID を変えてくれることもあります）。

## 別の Apple ID で入れる

ipa は署名なしで、プロビジョニングプロファイル・entitlements・チーム ID・キーチェーンなど、
特定の Apple ID に結びつくものは入っていません。アプリもバンドル ID に頼らずに動きます
（保存先はアプリ自身のフォルダ）。どの Apple ID でも署名し直せば入ります。

ただし、バンドル ID は世界で 1 つのチームしか使えません。既定の `io.github.captainjf.soundpuff`
は登録済みなので、別の Apple ID では次のどちらかにしてください。

- **Sideloadly や AltStore で入れる**: バンドル ID は自動で（または「Change bundle ID」で）
  その人用に変えられるので、配った ipa をそのまま使えます。
- **自分でビルドする**: 重ならないバンドル ID を付けて作ります。

  ```bash
  BUNDLE_ID=com.あなたの名前.soundpuff scripts/ios-build.sh ipa
  ```

  あとは「実機の iPhone に入れる」の手順どおり、その ID のプロファイルで署名します。

バンドル ID が違うと別のアプリ扱いになり、ログインや保存した設定は引き継がれません
（入れ直したら最初にログインし直します）。

## できること・まだのこと（第1段階）

- できる: ログイン（soundcloud.com のログイン画面を WebView で開き、`oauth_token` クッキーを受け取る）、
  ホーム・検索・ライブラリ、再生、画面を消しても・ほかのアプリにしても再生が続く、
  ロック画面とコントロールセンターでの曲名表示と再生・一時停止・前後の曲・シーク。
- 流れる背景は iOS では `crates/core/src/backdrop_wgpu.rs`（GL 版と同じ中身を WGSL にしたもの）で描く。
- ロック画面にジャケット画像も出す（t500x500 を取ってきて MPMediaItemArtwork に渡す）。
- 検索欄は Android と同じく、画面上に本物の入力欄（UITextField）を重ねて直接入力する（日本語入力も OS のまま使える）。
- 対象外: アプリ内のアップデート通知は Android の apk 向けなので iOS では出さない。

## 速さと通信量

- ホームの棚・自分のプロフィール・最近再生は、前回の答えを端末に置いておき、起動したらまずそれを出して、新しい答えが届いたら差し替える（ホームの棚はサーバーの返事に 1.5 秒ほどかかるため）。サインアウトで消える。
- ジャケット画像は端末に保存し、2 回目からはネットから取らない（1000 枚を超えたら起動時に空にする）。
- ライブラリの各リスト（いいね・プレイリスト・フォロー中・履歴）は、そのタブを開いたときに 1 本ずつ取る。
- ビルドは `opt-level = "s"`（`Cargo.toml` の `[profile.ios]`）。
