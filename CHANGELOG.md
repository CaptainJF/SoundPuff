# Changelog

Each version's section goes into its GitHub release, and the app shows it in the update
dialog: the lines starting with `- ` under the line `日本語` in Japanese, under `English`
in English and under `한국어` in Korean (English is shown where there's no Korean).
The notes stay plain text, since older versions of the app show them as they are.

## v0.1.22

日本語
- 歌詞の全画面表示で、今歌っている行以外をぼかすようにしました。離れた行ほど強くぼけます（手でスクロール中はぼかしません）
- Mac で、再生中ビューの左上に暗い帯が出ていたのを直し、「⌄」と「…」を窓のボタンと同じ高さにそろえました
- Mac で、歌詞の自動割り当てが動かなかったのを直しました（Homebrew の whisper-cpp を使います）

English
- Full-screen lyrics now blur the lines not being sung, more the further away (not while you scroll by hand)
- Mac: fixed a dark strip at the top left of now playing, and lined up ⌄ and … with the window buttons
- Mac: automatic lyric timing works now (it uses whisper-cpp from Homebrew)

한국어
- 가사 전체 화면에서 지금 부르는 줄 이외를 흐리게 했습니다. 멀리 있는 줄일수록 더 흐려집니다 (손으로 스크롤하는 중에는 흐리게 하지 않습니다)
- Mac에서 재생 화면 왼쪽 위에 어두운 띠가 나오던 것을 고치고, 「⌄」와 「…」를 창 버튼과 같은 높이로 맞췄습니다
- Mac에서 가사 자동 타이밍이 작동하지 않던 것을 고쳤습니다 (Homebrew의 whisper-cpp를 사용합니다)

## v0.1.21

日本語
- 再生画面と一覧の背景で、ジャケットの色がゆっくり流れるようになりました。新しいテーマ「Flow」も追加しました
- 白っぽいジャケットのときは背景を自動で暗くして、文字が読みやすいようにしました
- ホームの「Play it back」の上に「ジャンル別トレンド」を追加しました。ジャンルを選んで、その中で人気の曲をすぐ再生できます
- 検索・アーティストの曲一覧・コメントで、「もっと見る」を押さなくても下までスクロールすると続きが出るようにしました
- Mac で、アップデートが「zip を展開できませんでした」で失敗することがあったのを直しました。アプリをアプリケーションフォルダの外で開いているときは、移すよう案内します
- Mac で、窓のボタン（閉じる・しまう・広げる）を上のバーの真ん中にそろえました

English
- The backdrop in now playing and the lists now has the cover's colours slowly flowing, and there's a new Flow theme
- Bright covers darken the backdrop on their own, so text stays easy to read
- Home has Trending by genre above Play it back: pick a genre and play what's popular in it
- Search, an artist's songs and comments load more as you reach the bottom, with no もっと見る button
- Mac: fixed updates sometimes failing with "zip を展開できませんでした"; if the app isn't in Applications, it asks you to move it there first
- Mac: the window buttons sit on the middle line of the top bar

한국어
- 재생 화면과 목록의 배경에서 커버 색이 천천히 흐르도록 했습니다. 새 테마 「Flow」도 추가했습니다
- 밝은 커버일 때는 배경을 자동으로 어둡게 해서 글자가 잘 보이도록 했습니다
- 홈의 「Play it back」 위에 「장르별 트렌드」를 추가했습니다. 장르를 골라 그 안의 인기 곡을 바로 재생할 수 있습니다
- 검색・아티스트 곡 목록・댓글에서 「더 보기」를 누르지 않아도 아래까지 스크롤하면 이어서 나오도록 했습니다
- Mac에서 업데이트가 「zip を展開できませんでした」로 실패하던 문제를 고쳤습니다. 앱이 응용 프로그램 폴더 밖에 있으면 옮기도록 안내합니다
- Mac에서 창 버튼(닫기・최소화・확대)을 위쪽 바의 가운데에 맞췄습니다

## v0.1.20

日本語
- 設定に「テーマ」を追加しました。Puff・Midnight Neon・Sakura・Forest・Vinyl・Glass・Paper・Ocean の 8 種類から選ぶと、色・背景・光り方・歌詞の見え方がまとめて変わります
- 再生キューと再生画面のキューで、曲をドラッグして好きな順番に並べ替えられるようにしました
- 歌詞が無い曲で、自分で歌詞とタイミングを付けて申請できるようにしました。確認されて登録されたり、却下されたりすると通知でお知らせします
- Mac で、窓の左上に Mac のボタン（閉じる・しまう・広げる）が出て、影や角の丸みもふつうの窓と同じになるようにしました

English
- Added Themes to settings: pick Puff, Midnight Neon, Sakura, Forest, Vinyl, Glass, Paper or Ocean, and the colours, backdrop, glow and lyrics look change together
- Songs in the queue, and in now playing's queue, can be dragged into any order
- Songs without lyrics: you can now write and time them yourself and send them in; Notifications tells you when they're added or turned down
- Mac: the window has the usual Mac buttons at its top left, and its own shadow and round corners

한국어
- 설정에 「테마」를 추가했습니다. Puff・Midnight Neon・Sakura・Forest・Vinyl・Glass・Paper・Ocean 8가지 중에서 고르면 색・배경・빛나는 효과・가사 보이는 방식이 한꺼번에 바뀝니다
- 재생 대기열과 재생 화면의 대기열에서 곡을 드래그해 원하는 순서로 바꿀 수 있게 했습니다
- 가사가 없는 곡에 직접 가사와 타이밍을 붙여 신청할 수 있게 했습니다. 확인되어 등록되거나 거절되면 알림으로 알려 줍니다
- Mac에서 창 왼쪽 위에 Mac 버튼(닫기・최소화・확대)이 나오고, 그림자와 둥근 모서리도 보통 창과 같아지도록 했습니다

## v0.1.19

日本語
- 歌詞のタイミング付けで、どの行の後ろにもあとから休みを入れられるようにしました。B で入れた休みは選ばれた状態になり、すぐ −0.1 / +0.1 で合わせられます
- 歌詞のタイミング付けで、行を選んで削除できるようにしました
- 「最初から」を押したとき、本当にやり直すか確認するようにしました

English
- Lyrics timing: a break can now be put after any line later on, and a break added with B comes out selected, so −0.1 / +0.1 move it at once
- Lyrics timing: a selected line can be deleted
- Lyrics timing: "Start over" now asks first

한국어
- 가사 타이밍 맞추기에서 어느 줄 뒤에든 나중에 쉼을 넣을 수 있게 했습니다. B로 넣은 쉼은 선택된 상태가 되어 바로 −0.1 / +0.1로 맞출 수 있습니다
- 가사 타이밍 맞추기에서 줄을 선택해 지울 수 있게 했습니다
- 「처음부터」를 누르면 정말 다시 할지 묻도록 했습니다

## v0.1.18

日本語
- 左のバーに「通知」を追加しました。歌詞の登録をお願いした曲に歌詞が登録されると「歌詞リクエストが受理されました！」とお知らせし、そこから曲を再生して歌詞を見られます

English
- Added Notifications to the sidebar: when lyrics you asked for are added, it tells you, and you can play the song with its lyrics from there

한국어
- 왼쪽 바에 「알림」을 추가했습니다. 가사 등록을 요청한 곡에 가사가 등록되면 알려 주고, 거기서 곡을 재생해 가사를 볼 수 있습니다

## v0.1.17

日本語
- 再生画面のジャケットが、サイドパネルを閉じているときに小さくなっていた問題を直しました
- サイドパネルを開け閉めするとき、ジャケットが一度小さくなってから大きくなる問題を直しました
- 歌詞の登録・登録のお願いが、アカウントによってはできなかった問題を直しました

English
- Fixed the Now playing cover being too small with the side panel closed
- Fixed the cover shrinking for a moment while the side panel opens or closes
- Fixed adding lyrics and asking for lyrics not working for some accounts

한국어
- 사이드 패널을 닫았을 때 재생 화면의 커버가 작아지던 문제를 고쳤습니다
- 사이드 패널을 열고 닫을 때 커버가 잠깐 작아졌다 커지던 문제를 고쳤습니다
- 일부 계정에서 가사 등록과 가사 등록 요청이 되지 않던 문제를 고쳤습니다

## v0.1.16

日本語
- 再生画面に歌詞を表示するようにしました（LRCLIB・Unison）。歌っている行が光り、単語ごとのタイミングにも対応。ズレはボタンで調整できます
- 自分の曲に歌詞を登録できるようになりました。曲を流しながら行ごとにタイミングを付けられ、休み（B）、行の長押し移動、時刻の手入力、±0.1秒の調整に対応
- 歌声を聞き取って時刻を自動で割り当てる機能を試験的に追加しました（初回に whisper.cpp と認識モデル 約490MB をダウンロードします）
- 登録した歌詞は SoundPuff Lyrics（captainjf.github.io/SoundPuff/lyrics）に載ります。あとから修正・削除でき、LRCLIB にも送れます
- 自分の曲ではない曲は、管理者に歌詞の登録をお願いできるようになりました
- いいねのシャッフルが、読み込んだ分だけでなく、いいねした曲すべてから選ぶようになりました
- 検索欄に SoundCloud のリンクを貼ると、その曲・アーティスト・プレイリストを開けるようにしました
- 歌詞サイトの「SoundPuffで聴く」から、SoundPuff で曲を開けるようにしました
- 暗号化 HLS（AES-128）、MPEG-TS、Opus の曲も再生できるようにしました。DRM 付きの曲は飛ばして、ブラウザで開けるようにしました
- 再生先のデバイスを切り替えられるようにしました
- 途中から再生したときやシークしたときの「プチッ」という音を減らしました
- タスクバーを常に表示していると、最大化したときに画面がずれる問題を直しました
- 画面幅が狭いときの表示と、再生画面のジャケットの位置を直しました
- アイコンに Lucide（ISC ライセンス）を使っています

English
- Lyrics on the Now playing screen (LRCLIB, Unison): the sung line lights up, word by word where timed, with buttons to shift the timing
- Add lyrics to your own songs: time each line while the song plays, with breaks (B), drag to reorder, typed-in times and 0.1 s nudges
- Experimental: time the lines automatically by listening to the song (downloads whisper.cpp and a ~490 MB model the first time)
- Lyrics you add go on SoundPuff Lyrics (captainjf.github.io/SoundPuff/lyrics), can be changed or removed later, and can also be sent to LRCLIB
- For songs that aren't yours, ask the admin to add the lyrics
- Shuffling your likes now picks from every liked song, not just the ones loaded so far
- Paste a SoundCloud link into search to open that song, artist or playlist
- "Listen in SoundPuff" on the lyrics site opens the song in the app
- AES-128 encrypted HLS, MPEG-TS and Opus streams now play; DRM-protected songs are skipped, with a way to open them in the browser
- Choose which device to play on
- Fewer clicks when starting mid-song or seeking
- Fixed the window being off when maximized with the taskbar always shown
- Fixed the layout in narrow windows and the cover's place on Now playing
- Icons are from Lucide (ISC licence)

한국어
- 재생 화면에 가사를 표시합니다(LRCLIB, Unison). 부르는 줄이 빛나고, 단어별 타이밍도 지원하며, 버튼으로 싱크를 조정할 수 있습니다
- 내 곡에 가사를 등록할 수 있습니다. 곡을 들으며 줄마다 타이밍을 넣고, 쉬는 부분(B), 길게 눌러 줄 이동, 시간 직접 입력, ±0.1초 조정을 지원합니다
- 노래를 듣고 시간을 자동으로 넣는 기능을 시험적으로 추가했습니다(처음에 whisper.cpp와 약 490MB 모델을 내려받습니다)
- 등록한 가사는 SoundPuff Lyrics(captainjf.github.io/SoundPuff/lyrics)에 올라가며, 나중에 수정·삭제할 수 있고 LRCLIB에도 보낼 수 있습니다
- 내 곡이 아닌 곡은 관리자에게 가사 등록을 요청할 수 있습니다
- 좋아요 셔플이 불러온 곡만이 아니라 좋아요한 모든 곡에서 고릅니다
- 검색창에 SoundCloud 링크를 붙여넣으면 그 곡·아티스트·플레이리스트를 엽니다
- 가사 사이트의 "SoundPuff로 듣기"로 앱에서 곡을 엽니다
- AES-128 암호화 HLS, MPEG-TS, Opus 곡도 재생합니다. DRM 곡은 건너뛰고 브라우저로 열 수 있습니다
- 재생할 기기를 고를 수 있습니다
- 중간부터 재생하거나 탐색할 때 나던 "딱" 소리를 줄였습니다
- 작업 표시줄을 항상 표시할 때 최대화하면 화면이 어긋나던 문제를 고쳤습니다
- 좁은 창의 화면과 재생 화면의 커버 위치를 고쳤습니다
- 아이콘은 Lucide(ISC 라이선스)를 사용합니다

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
