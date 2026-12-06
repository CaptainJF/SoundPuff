# Changelog

Each version's section goes into its GitHub release, and the app shows it in the update
dialog: the lines starting with `- ` under the line `日本語` in Japanese, under `English`
in English and under `한국어` in Korean (English is shown where there's no Korean).
The notes stay plain text, since older versions of the app show them as they are.

## v0.1.15

日本語
- 設定で、ダークテーマの色を4種類（デフォルト・ミッドナイト・モカ・AMOLED）から選べるようにしました
- アクセントカラーを8色から選べるようにしました。カラーコードで好きな色にもできます
- 再生バーやボタンを2色のグラデーションにできるようにしました

English
- Settings now let you pick one of four dark theme colours: Default, Midnight, Mocha and AMOLED
- Pick one of eight accent colours, or any colour by its code
- The progress bar and buttons can be a two-colour gradient

한국어
- 설정에서 다크 테마 색상을 4가지(기본·미드나이트·모카·AMOLED) 중에서 고를 수 있습니다
- 강조 색상을 8가지 중에서 고르거나, 색상 코드로 원하는 색을 쓸 수 있습니다
- 재생 바와 버튼을 2색 그라데이션으로 만들 수 있습니다

## v0.1.14

日本語
- MP3 でしか配信されていない曲も再生できるようにしました（Go+ の曲の30秒試聴など、今まで何も鳴らなかった曲）

English
- Tracks that only come as MP3 now play (for example the 30-second previews of some Go+ tracks, which used to stay silent)

한국어
- MP3로만 제공되는 곡도 재생되도록 했습니다 (일부 Go+ 곡의 30초 미리듣기처럼 지금까지 소리가 나지 않던 곡)

## v0.1.13

日本語
- Windows 10 と古い Intel のグラフィックで、画面がずれて黒い帯やフチが出たり、下のバーが切れたりする問題を直しました
- 文字がボタンやバーの上下中央に来るようにしました（Windows 10 で上にずれていたのを直しました）
- 設定に「デバッグ情報をコピー」を追加しました（表示がおかしいときに送ってください）
- メニューのスイッチに輪郭を付けて、オフでも見やすくしました

English
- Fixed the picture being offset on Windows 10 with older Intel graphics (a black strip or edge, the bottom bar cut off)
- Text now sits in the vertical middle of buttons and bars (it sat high on Windows 10)
- Added "Copy debug info" to settings, for when the window looks wrong
- Menu switches have an outline, so they're easier to see when off

한국어
- Windows 10과 오래된 Intel 그래픽에서 화면이 어긋나 검은 띠나 테두리가 생기고 아래 바가 잘리던 문제를 고쳤습니다
- 글자가 버튼과 바의 세로 가운데에 오도록 했습니다 (Windows 10에서 위로 치우치던 문제)
- 설정에 "디버그 정보 복사"를 추가했습니다 (화면이 이상할 때 보내 주세요)
- 메뉴 스위치에 테두리를 넣어 꺼져 있어도 잘 보이게 했습니다

## v0.1.12

日本語
- 再生画面の「…」メニューに、再生速度（スロー〜ナイトコア）とイコライザーを追加しました
- 曲と曲をなめらかにつなぐクロスフェードを追加しました（3・6・10秒）
- キューの最後まで来たら、似た曲を自動で流せるようにしました
- 再生画面に波形のシークバーを出せるようにしました。コメントがその時間の位置に表示されます（メニューでオン・オフ）

English
- Added playback speed (slow to nightcore) and an equalizer to the "…" menu in the player
- Added crossfade between songs (3, 6 or 10 seconds)
- When the queue ends, similar songs can keep playing
- The player can show a waveform seek bar with comments at their times (on or off in the menu)

한국어
- 재생 화면의 "…" 메뉴에 재생 속도(슬로우~나이트코어)와 이퀄라이저를 추가했습니다
- 곡과 곡을 부드럽게 잇는 크로스페이드를 추가했습니다 (3·6·10초)
- 대기열이 끝나면 비슷한 곡을 자동으로 재생할 수 있습니다
- 재생 화면에 파형 탐색 바를 표시할 수 있고, 댓글이 해당 시간 위치에 나옵니다 (메뉴에서 켜기·끄기)

## v0.1.11

日本語
- ミニプレイヤーを追加しました（横長・正方形を設定で選べます。常に手前に表示できます）
- 概要欄やコメントの @メンションとリンクを押せるようにしました（SoundCloud のリンクはアプリ内で開きます）
- ジャケット画像を高画質にしました
- ボタンにカーソルを合わせたときに動いてしまう問題と、設定の文字がはみ出る問題を直しました

English
- Added a mini player (wide or square, chosen in settings, can stay on top)
- @mentions and links in descriptions and comments can be clicked (SoundCloud links open in the app)
- Covers are shown in higher quality
- Fixed buttons moving under the pointer and labels overflowing in settings

한국어
- 미니 플레이어를 추가했습니다 (가로형·정사각형을 설정에서 선택, 항상 위에 표시 가능)
- 설명란과 댓글의 @멘션과 링크를 누를 수 있습니다 (SoundCloud 링크는 앱 안에서 열립니다)
- 앨범 커버를 고화질로 표시합니다
- 버튼에 커서를 올리면 움직이는 문제와 설정의 글자가 넘치는 문제를 고쳤습니다

## v0.1.10

日本語
- Windows 10 で画面の上に黒い帯が出て、クリックする位置がずれる問題を直しました

English
- Fixed a black strip at the top on Windows 10 that made clicks land in the wrong place

한국어
- Windows 10에서 화면 위에 검은 띠가 생겨 클릭 위치가 어긋나는 문제를 고쳤습니다

## v0.1.9

日本語
- ログインしていなくても、ライブラリ（ダウンロード）を開けるようにしました
- Windows 10 でクリックする位置がずれることがある問題に対処しました

English
- The Library (downloads) is available without signing in
- Fixed clicks landing in the wrong place on some Windows 10 PCs

한국어
- 로그인하지 않아도 보관함(다운로드)을 열 수 있습니다
- 일부 Windows 10에서 클릭 위치가 어긋나는 문제를 고쳤습니다

## v0.1.8

日本語
- Discord のプロフィールに、再生中の曲（ジャケット・再生バー・いいね数・再生数）を表示するようにしました
- 一時停止中にアーティストのページを開いていると、そのプロフィールを Discord に表示します
- 設定でオフにしたり、一時停止中は消したりできます

English
- Shows the song you're playing on your Discord profile (cover, progress bar, likes and plays)
- While paused on an artist's page, Discord shows that profile
- Can be turned off, or hidden while paused, in Settings

한국어
- 재생 중인 곡을 Discord 프로필에 표시합니다 (커버·재생 바·좋아요 수·재생 수)
- 일시 정지 중에 아티스트 페이지를 열면 그 프로필을 Discord에 표시합니다
- 설정에서 끄거나 일시 정지 중에는 숨길 수 있습니다

## v0.1.7

日本語
- 韓国語に対応しました（設定 → 言語）

English
- Korean is now available (Settings → Language)

한국어
- 한국어를 지원합니다 (설정 → 언어)

## v0.1.6

日本語
- アップデートするときに、何が変わったのかをこの画面で確認できるようになりました

English
- The update dialog now shows what's new in each version

## v0.1.5

日本語
- ウィンドウを最小化していても、キーボードのメディアキーで再生・停止できるようになりました

English
- Media keys work while the window is minimized

## v0.1.4

日本語
- しばらく使っていてログインの期限が切れても、自動でログインし直すようになりました

English
- The sign-in is renewed by itself when it runs out
