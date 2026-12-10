#!/bin/bash
# SoundPuff の iOS 版を作る（Xcode プロジェクトなし。Rust でバイナリを作り、.app に詰める）。
#   scripts/ios-build.sh sim      シミュレーター用の .app を作り、起動中のシミュレーターに入れて起動する
#   scripts/ios-build.sh ipa      実機用の署名なし ipa を作る（Sideloadly などで自分の Apple ID で署名して入れる）
# 環境変数 BUNDLE_ID でバンドル ID を変えられる（無料の Apple ID では他の人と重ならない ID が要る）。
set -euo pipefail
cd "$(dirname "$0")/.."
MODE="${1:-sim}"
BUNDLE_ID="${BUNDLE_ID:-io.github.captainjf.soundpuff}"
VERSION="$(grep -m1 '^version' crates/mobile/Cargo.toml | cut -d'"' -f2)"
case "$MODE" in
  sim) TARGET=aarch64-apple-ios-sim; PLATFORM=iPhoneSimulator; VT_PLATFORM=iossim ;;
  ipa) TARGET=aarch64-apple-ios; PLATFORM=iPhoneOS; VT_PLATFORM=ios ;;
  *) echo "使い方: $0 [sim|ipa]"; exit 1 ;;
esac
export IPHONEOS_DEPLOYMENT_TARGET=15.0
cargo build -p soundpuff-mobile --profile ios --target "$TARGET" --bin soundpuff-ios

OUT="target/ios/$MODE"
APP="$OUT/SoundPuff.app"
rm -rf "$OUT"; mkdir -p "$APP"
cp "target/$TARGET/ios/soundpuff-ios" "$APP/SoundPuff"
# iOS 27 が、SDK 27 以降で作った「UIScene を使わないアプリ」を起動時に落とすため、SDK 26 で作った
# 扱いにする（winit は UIScene を使わない）。winit が UIScene に対応したら外す。
xcrun vtool -set-build-version "$VT_PLATFORM" 15.0 26.0 -replace -output "$APP/SoundPuff" "$APP/SoundPuff"
sed -e "s/__BUNDLE_ID__/$BUNDLE_ID/" -e "s/__VERSION__/$VERSION/g" -e "s/__PLATFORM__/$PLATFORM/" ios/Info.plist > "$APP/Info.plist"
plutil -lint "$APP/Info.plist" >/dev/null
for s in 2 3; do
  sips -z $((60*s)) $((60*s)) assets/icon-ios.png --out "$APP/AppIcon60x60@${s}x.png" >/dev/null
done
printf 'APPL????' > "$APP/PkgInfo"

if [ "$MODE" = sim ]; then
  codesign --force --sign - --timestamp=none "$APP"
  xcrun simctl boot "${SIM:-iPhone 17 Pro}" 2>/dev/null || true
  open "$(xcode-select -p)/Applications/Simulator.app" 2>/dev/null || true
  xcrun simctl install booted "$APP"
  xcrun simctl launch booted "$BUNDLE_ID"
  echo "シミュレーターで起動しました: $APP"
else
  rm -rf "$OUT/Payload"; mkdir -p "$OUT/Payload"
  cp -R "$APP" "$OUT/Payload/"
  (cd "$OUT" && rm -f SoundPuff.ipa && zip -qry SoundPuff.ipa Payload)
  rm -rf "$OUT/Payload"
  echo "署名なしの ipa を作りました: $OUT/SoundPuff.ipa"
fi
