//! The app's own text in Japanese (the source) or English. `tl("日本語")` is the text in
//! the language picked; a message with values is `tlf(tl("…{}…"), &[&a])`. What
//! SoundCloud sends (titles, names) stays as it comes. The language can change while the
//! app runs: every frame asks again.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The language shown: 0 Japanese, 1 English, 2 Korean.
static SHOWN: AtomicU8 = AtomicU8::new(0);

/// Language setting: as the device is set, or one of the three.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    System,
    Ja,
    En,
    Ko,
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::System, Lang::Ja, Lang::En, Lang::Ko];
    pub fn code(self) -> &'static str {
        match self {
            Lang::System => "system",
            Lang::Ja => "ja",
            Lang::En => "en",
            Lang::Ko => "ko",
        }
    }
    pub fn from_code(s: &str) -> Lang {
        match s.trim() {
            "ja" => Lang::Ja,
            "en" => Lang::En,
            "ko" => Lang::Ko,
            _ => Lang::System,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Lang::System => tl("デバイスに合わせる"),
            Lang::Ja => "日本語",
            Lang::En => "English",
            Lang::Ko => "한국어",
        }
    }
}

/// Makes `lang` the one shown.
pub fn set(lang: Lang) {
    let shown = match lang {
        Lang::Ja => 0,
        Lang::En => 1,
        Lang::Ko => 2,
        Lang::System => match system_lang() {
            "ja" => 0,
            "ko" => 2,
            _ => 1,
        },
    };
    SHOWN.store(shown, Ordering::Relaxed);
}

/// The language shown, as a code: "ja", "en" or "ko".
pub fn code() -> &'static str {
    ["ja", "en", "ko"][SHOWN.load(Ordering::Relaxed).min(2) as usize]
}

#[cfg(windows)]
fn system_lang() -> &'static str {
    // LANGID's low 10 bits are the primary language: 0x11 Japanese, 0x12 Korean.
    match unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff {
        0x11 => "ja",
        0x12 => "ko",
        _ => "en",
    }
}

#[cfg(not(windows))]
fn system_lang() -> &'static str {
    let l = std::env::var("LANG").unwrap_or_default();
    if l.starts_with("ja") {
        "ja"
    } else if l.starts_with("ko") {
        "ko"
    } else {
        "en"
    }
}

/// `ja` in the language shown.
pub fn tl(ja: &'static str) -> &'static str {
    static EN_MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    static KO_MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let en = || EN_MAP.get_or_init(|| EN.iter().copied().collect()).get(ja).copied().unwrap_or(ja);
    match code() {
        "en" => en(),
        // Korean, or English where there's no Korean yet.
        "ko" => KO_MAP.get_or_init(|| KO.iter().copied().collect()).get(ja).copied().unwrap_or_else(en),
        _ => ja,
    }
}

/// The Japanese source of `shown` (text `tl` gave), for code that acts on a label.
pub fn source(shown: &str) -> &str {
    match code() {
        "en" => EN.iter().find(|(_, en)| *en == shown).map_or(shown, |(ja, _)| ja),
        "ko" => KO.iter().chain(EN).find(|(_, t)| *t == shown).map_or(shown, |(ja, _)| ja),
        _ => shown,
    }
}

/// `template` with each `{}` replaced by the next value.
pub fn tlf(template: &str, values: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut it = values.iter();
    let mut rest = template;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(v) = it.next() {
            out.push_str(&v.to_string());
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

const EN: &[(&str, &str)] = &[
    ("client_id が見つかりません ({} scripts)", "client_id not found ({} scripts)"),
    ("この種類のリンクには対応していません: {}", "This kind of link isn't supported: {}"),
    ("すでにこのプレイリストに入っています", "Already in this playlist"),
    ("アカウントを読めません", "Couldn't read the account"),
    ("ユーザーです", "That's a user"),
    ("空です", "Empty"),
    ("再生できる形式がありません", "No playable format"),
    ("フォロワー {}", "{} followers"),
    ("ログインが必要です", "Sign in required"),
    ("samples がありません", "No samples"),
    ("再生URLが取れません", "Couldn't get the stream URL"),
    ("{} は背景に使えません（画像・GIF・動画のみ）", "{} can't be a background (images, GIFs and videos only)"),
    ("コピーできませんでした: {}", "Couldn't copy: {}"),
    ("「{}」を背景にしました", "Set \u{201c}{}\u{201d} as the background"),
    ("背景を読み込めませんでした: {}", "Couldn't load the background: {}"),
    ("取り込めませんでした: {}", "Couldn't import: {}"),
    ("フレームがありません", "No frames"),
    ("動画・Web 壁紙 {} 件", "{} video and web wallpapers"),
    ("　·　シーン壁紙 {} 件は Wallpaper Engine 専用のため対象外", "  ·  {} scene wallpapers need Wallpaper Engine and are left out"),
    ("動画の再生には ffmpeg が必要です（見つかりません）", "Videos need ffmpeg (not found)"),
    ("動画を読めませんでした", "Couldn't read the video"),
    ("動画の大きさを読めませんでした", "Couldn't read the video's size"),
    ("背景", "Background"),
    ("アプリの後ろに、好きな画像・GIF・動画を表示します", "Show any image, GIF or video behind the app"),
    ("マイ背景", "My backgrounds"),
    ("選ぶとコピーされ、ワークショップの購読をやめても使えます", "Picking one copies it, so it keeps working after you unsubscribe"),
    ("ファイルをこの画面にドロップしても追加できます", "You can also drop files onto this window"),
    ("完了", "Done"),
    ("ここにドロップ", "Drop here"),
    ("画像・GIF・動画", "Images, GIFs, videos"),
    ("追加", "Add"),
    ("背景なし（曲のジャケット）", "No background (the song's cover)"),
    ("なし", "None"),
    ("見た目", "Look"),
    ("暗くする", "Darken"),
    ("ぼかし", "Blur"),
    ("パネルの濃さ", "Panel opacity"),
    ("表示", "Fit"),
    ("画面いっぱい", "Fill"),
    ("全体を表示", "Fit whole"),
    ("動き", "Motion"),
    ("動く背景", "Animated background"),
    ("動画・GIF を再生します", "Plays videos and GIFs"),
    ("静止画で表示（軽量）", "Shown as a still (lighter)"),
    ("裏にある間は停止", "Pause when in the background"),
    ("ウィンドウが前面にない間は止めます", "Stops while the window isn't in front"),
    ("背景を選ぶと、見た目を調整できます", "Pick a background to adjust how it looks"),
    ("「動き」は動画・GIF の背景で効きます", "Motion applies to video and GIF backgrounds"),
    ("WE · 動画", "WE · Video"),
    ("動画", "Video"),
    ("ライブラリを探しています…", "Looking for the library…"),
    ("Web 壁紙は、プレビュー画像（GIF なら動きます）で表示します", "Web wallpapers show as their preview image (animated if it's a GIF)"),
    ("追加済み", "Added"),
    ("コピー中…", "Copying…"),
    ("「動く背景」がオンのときに使えます", "Available when Animated background is on"),
    ("曲のURLがありません", "The song has no URL"),
    ("yt-dlp を用意できませんでした", "Couldn't set up yt-dlp"),
    ("yt-dlp を起動できません", "Couldn't start yt-dlp"),
    ("保存したファイルが見つかりません", "The saved file wasn't found"),
    ("失敗しました", "Failed"),
    ("ログイン画面を開けませんでした（WebView2 が必要です）", "Couldn't open the sign-in window (WebView2 is required)"),
    ("検索できませんでした: {}", "Search failed: {}"),
    ("読み込めませんでした: {}", "Couldn't load: {}"),
    ("プレイリストを読み込めませんでした: {}", "Couldn't load the playlist: {}"),
    ("「{}」を再生できません: {}", "Can't play \u{201c}{}\u{201d}: {}"),
    ("ホームを読み込めませんでした: {}", "Couldn't load Home: {}"),
    ("「{}」を読み込めませんでした: {}", "Couldn't load \u{201c}{}\u{201d}: {}"),
    ("{}　·　{} 曲", "{}  ·  {} songs"),
    ("ログインできませんでした: {}", "Couldn't sign in: {}"),
    ("「{}」を検索", "Search for \u{201c}{}\u{201d}"),
    ("再生できませんでした: {}", "Couldn't play: {}"),
    ("ダウンロードしました: {}", "Downloaded: {}"),
    ("ダウンロードできませんでした: {}", "Couldn't download: {}"),
    ("ステーションを開けませんでした: {}", "Couldn't open the station: {}"),
    ("できませんでした: {}", "Couldn't do that: {}"),
    ("ブラウザで曲のページを開きました。そこで{}してください", "Opened the song's page in your browser. Use {} there"),
    ("コメント {}", "Comments {}"),
    ("{}後に止めます", "Stopping in {}"),
    ("{}分", "{} min"),
    ("「{}」に追加しました", "Added to \u{201c}{}\u{201d}"),
    ("{}  ·  試聴のみ", "{}  ·  Preview only"),
    ("{} 回再生", "{} plays"),
    ("アーティスト  ·  フォロワー {}", "Artist  ·  {} followers"),
    ("曲  ·  {}", "Song  ·  {}"),
    ("{} フォロワー", "{} followers"),
    ("{} フォロー中", "{} following"),
    ("{} トラック", "{} tracks"),
    ("{} 曲", "{} songs"),
    ("プレイリスト  ·  {} 曲  ·  {}", "Playlist  ·  {} songs  ·  {}"),
    ("▶ {} 回再生", "▶ {} plays"),
    ("ビジュアライザー: {}", "Visualizer: {}"),
    ("{}分前", "{}m ago"),
    ("{}時間前", "{}h ago"),
    ("{}日前", "{}d ago"),
    ("{}か月前", "{}mo ago"),
    ("{}年前", "{}y ago"),
    ("概要", "About"),
    ("いいね", "Like"),
    ("プレイリスト", "Playlists"),
    ("アルバム", "Albums"),
    ("ステーション", "Stations"),
    ("フォロー中", "Following"),
    ("履歴", "History"),
    ("ダウンロード", "Downloads"),
    ("ダウンロードしました", "Downloaded"),
    ("ステーションを再生しています", "Playing the station"),
    ("スリープタイマーで止めました", "Stopped by the sleep timer"),
    ("ホーム", "Home"),
    ("検索", "Search"),
    ("再生キュー", "Queue"),
    ("ライブラリ", "Library"),
    ("フィード", "Feed"),
    ("ログインすると", "Sign in to see"),
    ("フィード・いいね・プレイリストが", "your feed, likes and playlists"),
    ("見られるようになります", "here"),
    ("ログイン中…", "Signing in…"),
    ("ログイン", "Sign in"),
    ("曲、アーティスト、ジャンルを検索", "Search songs, artists, genres"),
    ("お知らせ", "Notifications"),
    ("お知らせはありません", "No notifications"),
    ("がいいねしました", " liked"),
    ("がリポストしました", " reposted"),
    ("からのお知らせ", " sent a notification"),
    ("トラックとプレイリストを見つけよう", "Discover tracks and playlists"),
    ("すべて見る", "See all"),
    ("すべて再生", "Play all"),
    ("ログインの有効期限が切れました。もう一度ログインしてください", "Your sign-in expired. Please sign in again"),
    ("ユーザー", "Users"),
    ("曲", "Songs"),
    ("ログアウト", "Sign out"),
    ("最近再生した", "Recently played"),
    ("お気に入りのステーション", "Liked stations"),
    ("いいねした曲はまだありません", "No liked songs yet"),
    ("再生履歴はまだありません", "No listening history yet"),
    ("フォルダを開く", "Open folder"),
    ("まだダウンロードした曲はありません。曲の「⋮」→「ダウンロード」で保存できます", "No downloads yet. Use a song's ⋮ → Download to save it"),
    ("まだ何もありません", "Nothing here yet"),
    ("読み込んでいます…", "Loading…"),
    ("フォロー中の人の新しい投稿", "New posts from people you follow"),
    ("リポスト", "Repost"),
    ("が曲を投稿しました", " posted a track"),
    ("フィードに投稿がありません。アーティストをフォローすると、ここに新しい曲が届きます", "Your feed is empty. Follow artists to see their new tracks here"),
    ("いいねを取り消す", "Unlike"),
    ("リポストを取り消す", "Undo repost"),
    ("リンクをコピー", "Copy link"),
    ("いいねの取り消し", "unlike"),
    ("リポストの取り消し", "undo repost"),
    ("プレイリストに追加", "Add to playlist"),
    ("プレイリストへの追加", "add to playlist"),
    ("リンクをコピーしました", "Link copied"),
    ("ダウンロードしています…", "Downloading…"),
    ("次に再生", "Play next"),
    ("次に再生します", "Playing next"),
    ("再生キューに追加", "Add to queue"),
    ("再生キューに追加しました", "Added to queue"),
    ("ステーションを開始", "Start station"),
    ("ステーションを読み込んでいます…", "Loading the station…"),
    ("この曲のステーションはありません", "This song has no station"),
    ("アーティストへ移動", "Go to artist"),
    ("リンクを開いています…", "Opening link…"),
    ("コメント", "Comments"),
    ("スリープタイマー", "Sleep timer"),
    ("ビジュアライザー", "Visualizer"),
    ("V で切替", "V to switch"),
    ("オフ", "Off"),
    ("15分", "15 min"),
    ("30分", "30 min"),
    ("45分", "45 min"),
    ("60分", "60 min"),
    ("曲の終わりまで", "End of song"),
    ("スリープタイマーをオフにしました", "Sleep timer off"),
    ("この曲の終わりで止めます", "Stopping at the end of this song"),
    ("曲の終わり", "End of song"),
    ("プレイリストがありません", "No playlists"),
    ("上の検索欄から探せます", "Search from the box above"),
    ("見つかりませんでした", "Nothing found"),
    ("トップの結果", "Top result"),
    ("その他の曲", "More songs"),
    ("読み込み中…", "Loading…"),
    ("もっと見る", "Show more"),
    ("アーティスト", "Artists"),
    ("再生", "Play"),
    ("シャッフル", "Shuffle"),
    ("✓ フォロー中", "✓ Following"),
    ("＋ フォロー", "+ Follow"),
    ("フォロー解除", "Unfollow"),
    ("フォロー", "Follow"),
    ("‹  プレイリスト", "‹  Playlists"),
    ("フォロワーはいません", "No followers"),
    ("フォローしている人はいません", "Not following anyone"),
    ("自己紹介はありません", "No bio"),
    ("曲がありません", "No songs"),
    ("まだ曲がありません。検索結果から曲を再生すると、ここに並びます。", "No songs yet. Play something from search and it shows up here."),
    ("人気曲", "Popular"),
    ("すべての曲", "All songs"),
    ("フォロワー", "Followers"),
    ("プレイリストはありません", "No playlists"),
    ("試聴のみ", "Preview only"),
    ("  キューの最後の曲です", "  Last song in the queue"),
    ("概要はありません", "No description"),
    ("コメントはまだありません", "No comments yet"),
    ("曲を選んでください", "Pick a song"),
    ("立体音響：オン（ヘッドホン向け）", "Spatial audio: on (for headphones)"),
    ("立体音響：オフ", "Spatial audio: off"),
    ("立体音響をオンにしました（ヘッドホンがおすすめです）", "Spatial audio on (headphones recommended)"),
    ("立体音響をオフにしました", "Spatial audio off"),
    ("注目のアーティスト", "Featured artists"),
    ("たった今", "Just now"),
    ("EXT-X-MAP がありません", "No EXT-X-MAP"),
    ("区切りがありません", "No segments"),
    ("トラックがありません", "No tracks"),
    ("バー", "Bars"),
    ("リング", "Ring"),
    ("波形", "Wave"),
    ("パルス", "Pulse"),
    ("コピーできません: {}", "Can't copy: {}"),
    ("壁紙のファイルが指定されていません", "The wallpaper names no file"),
    ("この Web 壁紙にはプレビューがないため使えません", "This web wallpaper has no preview, so it can't be used"),
    ("ファイル名が不正です", "Invalid file name"),
    ("アップデートできませんでした: {}", "Couldn't update: {}"),
    ("アップデート v{}", "Update v{}"),
    ("SoundPuff v{} があります", "SoundPuff v{} is available"),
    ("今のバージョン: v{}", "You have v{}"),
    ("再起動して更新", "Restart and update"),
    ("v{} の新しいところ", "What's new in v{}"),
    ("GitHub で詳しく見る ↗", "More on GitHub ↗"),
    ("あとで", "Later"),
    // Settings
    ("設定", "Settings"),
    ("言語", "Language"),
    ("テーマ", "Theme"),
    ("デバイスに合わせる", "Match device"),
    ("ライト", "Light"),
    ("ダーク", "Dark"),
];

const KO: &[(&str, &str)] = &[
    ("client_id が見つかりません ({} scripts)", "client_id를 찾을 수 없습니다 ({} scripts)"),
    ("この種類のリンクには対応していません: {}", "이 종류의 링크는 지원하지 않습니다: {}"),
    ("すでにこのプレイリストに入っています", "이미 이 플레이리스트에 있습니다"),
    ("アカウントを読めません", "계정을 읽을 수 없습니다"),
    ("ユーザーです", "사용자입니다"),
    ("空です", "비어 있습니다"),
    ("再生できる形式がありません", "재생할 수 있는 형식이 없습니다"),
    ("フォロワー {}", "팔로워 {}"),
    ("ログインが必要です", "로그인이 필요합니다"),
    ("samples がありません", "samples가 없습니다"),
    ("再生URLが取れません", "재생 URL을 가져올 수 없습니다"),
    ("{} は背景に使えません（画像・GIF・動画のみ）", "{}은(는) 배경으로 쓸 수 없습니다 (이미지·GIF·동영상만)"),
    ("コピーできませんでした: {}", "복사하지 못했습니다: {}"),
    ("「{}」を背景にしました", "\"{}\"을(를) 배경으로 설정했습니다"),
    ("背景を読み込めませんでした: {}", "배경을 불러오지 못했습니다: {}"),
    ("取り込めませんでした: {}", "가져오지 못했습니다: {}"),
    ("フレームがありません", "프레임이 없습니다"),
    ("動画・Web 壁紙 {} 件", "동영상·웹 배경화면 {}개"),
    ("　·　シーン壁紙 {} 件は Wallpaper Engine 専用のため対象外", "  ·  씬 배경화면 {}개는 Wallpaper Engine 전용이라 제외됩니다"),
    ("動画の再生には ffmpeg が必要です（見つかりません）", "동영상 재생에는 ffmpeg가 필요합니다 (찾을 수 없음)"),
    ("動画を読めませんでした", "동영상을 읽지 못했습니다"),
    ("動画の大きさを読めませんでした", "동영상 크기를 읽지 못했습니다"),
    ("背景", "배경"),
    ("アプリの後ろに、好きな画像・GIF・動画を表示します", "앱 뒤에 원하는 이미지·GIF·동영상을 표시합니다"),
    ("マイ背景", "내 배경"),
    ("選ぶとコピーされ、ワークショップの購読をやめても使えます", "선택하면 복사되어, 창작마당 구독을 취소해도 계속 쓸 수 있습니다"),
    ("ファイルをこの画面にドロップしても追加できます", "파일을 이 화면에 끌어다 놓아도 추가할 수 있습니다"),
    ("完了", "완료"),
    ("ここにドロップ", "여기에 놓기"),
    ("画像・GIF・動画", "이미지·GIF·동영상"),
    ("追加", "추가"),
    ("背景なし（曲のジャケット）", "배경 없음 (곡 커버)"),
    ("なし", "없음"),
    ("見た目", "모양"),
    ("暗くする", "어둡게"),
    ("ぼかし", "흐림"),
    ("パネルの濃さ", "패널 불투명도"),
    ("表示", "표시"),
    ("画面いっぱい", "화면 채우기"),
    ("全体を表示", "전체 보기"),
    ("動き", "움직임"),
    ("動く背景", "움직이는 배경"),
    ("動画・GIF を再生します", "동영상·GIF를 재생합니다"),
    ("静止画で表示（軽量）", "정지 이미지로 표시 (가벼움)"),
    ("裏にある間は停止", "뒤에 있을 때 정지"),
    ("ウィンドウが前面にない間は止めます", "창이 앞에 없는 동안 멈춥니다"),
    ("背景を選ぶと、見た目を調整できます", "배경을 선택하면 모양을 조정할 수 있습니다"),
    ("「動き」は動画・GIF の背景で効きます", "\"움직임\"은 동영상·GIF 배경에 적용됩니다"),
    ("WE · 動画", "WE · 동영상"),
    ("動画", "동영상"),
    ("ライブラリを探しています…", "라이브러리를 찾는 중…"),
    ("Web 壁紙は、プレビュー画像（GIF なら動きます）で表示します", "웹 배경화면은 미리보기 이미지로 표시됩니다 (GIF면 움직입니다)"),
    ("追加済み", "추가됨"),
    ("コピー中…", "복사 중…"),
    ("「動く背景」がオンのときに使えます", "\"움직이는 배경\"이 켜져 있을 때 사용할 수 있습니다"),
    ("曲のURLがありません", "곡 URL이 없습니다"),
    ("yt-dlp を用意できませんでした", "yt-dlp를 준비하지 못했습니다"),
    ("yt-dlp を起動できません", "yt-dlp를 실행할 수 없습니다"),
    ("保存したファイルが見つかりません", "저장한 파일을 찾을 수 없습니다"),
    ("失敗しました", "실패했습니다"),
    ("ログイン画面を開けませんでした（WebView2 が必要です）", "로그인 창을 열지 못했습니다 (WebView2가 필요합니다)"),
    ("検索できませんでした: {}", "검색하지 못했습니다: {}"),
    ("読み込めませんでした: {}", "불러오지 못했습니다: {}"),
    ("プレイリストを読み込めませんでした: {}", "플레이리스트를 불러오지 못했습니다: {}"),
    ("「{}」を再生できません: {}", "\"{}\"을(를) 재생할 수 없습니다: {}"),
    ("ホームを読み込めませんでした: {}", "홈을 불러오지 못했습니다: {}"),
    ("「{}」を読み込めませんでした: {}", "\"{}\"을(를) 불러오지 못했습니다: {}"),
    ("{}　·　{} 曲", "{}  ·  {}곡"),
    ("ログインできませんでした: {}", "로그인하지 못했습니다: {}"),
    ("「{}」を検索", "\"{}\" 검색"),
    ("再生できませんでした: {}", "재생하지 못했습니다: {}"),
    ("ダウンロードしました: {}", "다운로드했습니다: {}"),
    ("ダウンロードできませんでした: {}", "다운로드하지 못했습니다: {}"),
    ("ステーションを開けませんでした: {}", "스테이션을 열지 못했습니다: {}"),
    ("できませんでした: {}", "하지 못했습니다: {}"),
    ("ブラウザで曲のページを開きました。そこで{}してください", "브라우저에서 곡 페이지를 열었습니다. 거기서 {}을(를) 해 주세요"),
    ("コメント {}", "댓글 {}"),
    ("{}後に止めます", "{} 후에 멈춥니다"),
    ("{}分", "{}분"),
    ("「{}」に追加しました", "\"{}\"에 추가했습니다"),
    ("{}  ·  試聴のみ", "{}  ·  미리듣기만"),
    ("{} 回再生", "{}회 재생"),
    ("アーティスト  ·  フォロワー {}", "아티스트  ·  팔로워 {}"),
    ("曲  ·  {}", "곡  ·  {}"),
    ("{} フォロワー", "팔로워 {}"),
    ("{} フォロー中", "팔로잉 {}"),
    ("{} トラック", "트랙 {}"),
    ("{} 曲", "{}곡"),
    ("プレイリスト  ·  {} 曲  ·  {}", "플레이리스트  ·  {}곡  ·  {}"),
    ("▶ {} 回再生", "▶ {}회 재생"),
    ("ビジュアライザー: {}", "비주얼라이저: {}"),
    ("{}分前", "{}분 전"),
    ("{}時間前", "{}시간 전"),
    ("{}日前", "{}일 전"),
    ("{}か月前", "{}개월 전"),
    ("{}年前", "{}년 전"),
    ("概要", "정보"),
    ("いいね", "좋아요"),
    ("プレイリスト", "플레이리스트"),
    ("アルバム", "앨범"),
    ("ステーション", "스테이션"),
    ("フォロー中", "팔로잉"),
    ("履歴", "기록"),
    ("ダウンロード", "다운로드"),
    ("ダウンロードしました", "다운로드했습니다"),
    ("ステーションを再生しています", "스테이션을 재생하고 있습니다"),
    ("スリープタイマーで止めました", "취침 타이머로 멈췄습니다"),
    ("ホーム", "홈"),
    ("検索", "검색"),
    ("再生キュー", "재생 대기열"),
    ("ライブラリ", "라이브러리"),
    ("フィード", "피드"),
    ("ログインすると", "로그인하면"),
    ("フィード・いいね・プレイリストが", "피드·좋아요·플레이리스트를"),
    ("見られるようになります", "볼 수 있습니다"),
    ("ログイン中…", "로그인 중…"),
    ("ログイン", "로그인"),
    ("曲、アーティスト、ジャンルを検索", "곡, 아티스트, 장르 검색"),
    ("お知らせ", "알림"),
    ("お知らせはありません", "알림이 없습니다"),
    ("がいいねしました", " 님이 좋아요를 눌렀습니다"),
    ("がリポストしました", " 님이 리포스트했습니다"),
    ("からのお知らせ", " 님의 알림"),
    ("トラックとプレイリストを見つけよう", "트랙과 플레이리스트를 찾아보세요"),
    ("すべて見る", "모두 보기"),
    ("すべて再生", "모두 재생"),
    ("ログインの有効期限が切れました。もう一度ログインしてください", "로그인이 만료되었습니다. 다시 로그인해 주세요"),
    ("ユーザー", "사용자"),
    ("曲", "곡"),
    ("ログアウト", "로그아웃"),
    ("最近再生した", "최근 재생"),
    ("お気に入りのステーション", "좋아요한 스테이션"),
    ("いいねした曲はまだありません", "좋아요한 곡이 아직 없습니다"),
    ("再生履歴はまだありません", "재생 기록이 아직 없습니다"),
    ("フォルダを開く", "폴더 열기"),
    ("まだダウンロードした曲はありません。曲の「⋮」→「ダウンロード」で保存できます", "아직 다운로드한 곡이 없습니다. 곡의 ⋮ → 다운로드로 저장할 수 있습니다"),
    ("まだ何もありません", "아직 아무것도 없습니다"),
    ("読み込んでいます…", "불러오는 중…"),
    ("フォロー中の人の新しい投稿", "팔로잉한 사람의 새 게시물"),
    ("リポスト", "리포스트"),
    ("が曲を投稿しました", " 님이 곡을 올렸습니다"),
    ("フィードに投稿がありません。アーティストをフォローすると、ここに新しい曲が届きます", "피드에 게시물이 없습니다. 아티스트를 팔로우하면 새 곡이 여기에 표시됩니다"),
    ("いいねを取り消す", "좋아요 취소"),
    ("リポストを取り消す", "리포스트 취소"),
    ("リンクをコピー", "링크 복사"),
    ("いいねの取り消し", "좋아요 취소"),
    ("リポストの取り消し", "리포스트 취소"),
    ("プレイリストに追加", "플레이리스트에 추가"),
    ("プレイリストへの追加", "플레이리스트에 추가"),
    ("リンクをコピーしました", "링크를 복사했습니다"),
    ("ダウンロードしています…", "다운로드 중…"),
    ("次に再生", "다음에 재생"),
    ("次に再生します", "다음에 재생합니다"),
    ("再生キューに追加", "재생 대기열에 추가"),
    ("再生キューに追加しました", "재생 대기열에 추가했습니다"),
    ("ステーションを開始", "스테이션 시작"),
    ("ステーションを読み込んでいます…", "스테이션을 불러오는 중…"),
    ("この曲のステーションはありません", "이 곡의 스테이션이 없습니다"),
    ("アーティストへ移動", "아티스트로 이동"),
    ("リンクを開いています…", "링크를 여는 중…"),
    ("コメント", "댓글"),
    ("スリープタイマー", "취침 타이머"),
    ("ビジュアライザー", "비주얼라이저"),
    ("V で切替", "V로 전환"),
    ("オフ", "끄기"),
    ("15分", "15분"),
    ("30分", "30분"),
    ("45分", "45분"),
    ("60分", "60분"),
    ("曲の終わりまで", "곡이 끝날 때까지"),
    ("スリープタイマーをオフにしました", "취침 타이머를 껐습니다"),
    ("この曲の終わりで止めます", "이 곡이 끝나면 멈춥니다"),
    ("曲の終わり", "곡 끝"),
    ("プレイリストがありません", "플레이리스트가 없습니다"),
    ("上の検索欄から探せます", "위의 검색창에서 찾을 수 있습니다"),
    ("見つかりませんでした", "찾지 못했습니다"),
    ("トップの結果", "최상위 결과"),
    ("その他の曲", "다른 곡"),
    ("読み込み中…", "불러오는 중…"),
    ("もっと見る", "더 보기"),
    ("アーティスト", "아티스트"),
    ("再生", "재생"),
    ("シャッフル", "셔플"),
    ("✓ フォロー中", "✓ 팔로잉"),
    ("＋ フォロー", "+ 팔로우"),
    ("フォロー解除", "언팔로우"),
    ("フォロー", "팔로우"),
    ("‹  プレイリスト", "‹  플레이리스트"),
    ("フォロワーはいません", "팔로워가 없습니다"),
    ("フォローしている人はいません", "팔로우하는 사람이 없습니다"),
    ("自己紹介はありません", "소개가 없습니다"),
    ("曲がありません", "곡이 없습니다"),
    ("まだ曲がありません。検索結果から曲を再生すると、ここに並びます。", "아직 곡이 없습니다. 검색 결과에서 곡을 재생하면 여기에 표시됩니다."),
    ("人気曲", "인기곡"),
    ("すべての曲", "모든 곡"),
    ("フォロワー", "팔로워"),
    ("プレイリストはありません", "플레이리스트가 없습니다"),
    ("試聴のみ", "미리듣기만"),
    ("  キューの最後の曲です", "  대기열의 마지막 곡입니다"),
    ("概要はありません", "설명이 없습니다"),
    ("コメントはまだありません", "아직 댓글이 없습니다"),
    ("曲を選んでください", "곡을 선택하세요"),
    ("立体音響：オン（ヘッドホン向け）", "입체 음향: 켜짐 (헤드폰용)"),
    ("立体音響：オフ", "입체 음향: 꺼짐"),
    ("立体音響をオンにしました（ヘッドホンがおすすめです）", "입체 음향을 켰습니다 (헤드폰 권장)"),
    ("立体音響をオフにしました", "입체 음향을 껐습니다"),
    ("注目のアーティスト", "주목할 아티스트"),
    ("たった今", "방금"),
    ("EXT-X-MAP がありません", "EXT-X-MAP이 없습니다"),
    ("区切りがありません", "세그먼트가 없습니다"),
    ("トラックがありません", "트랙이 없습니다"),
    ("バー", "막대"),
    ("リング", "링"),
    ("波形", "파형"),
    ("パルス", "펄스"),
    ("コピーできません: {}", "복사할 수 없습니다: {}"),
    ("壁紙のファイルが指定されていません", "배경화면 파일이 지정되지 않았습니다"),
    ("この Web 壁紙にはプレビューがないため使えません", "이 웹 배경화면은 미리보기가 없어 사용할 수 없습니다"),
    ("ファイル名が不正です", "잘못된 파일 이름입니다"),
    ("アップデートできませんでした: {}", "업데이트하지 못했습니다: {}"),
    ("アップデート v{}", "업데이트 v{}"),
    ("SoundPuff v{} があります", "SoundPuff v{}이(가) 있습니다"),
    ("今のバージョン: v{}", "현재 버전: v{}"),
    ("再起動して更新", "다시 시작하고 업데이트"),
    ("v{} の新しいところ", "v{}의 새로운 점"),
    ("GitHub で詳しく見る ↗", "GitHub에서 자세히 보기 ↗"),
    ("あとで", "나중에"),
    ("設定", "설정"),
    ("言語", "언어"),
    ("テーマ", "테마"),
    ("デバイスに合わせる", "기기 설정에 맞추기"),
    ("ライト", "라이트"),
    ("ダーク", "다크"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fills_in_order() {
        assert_eq!(tlf("{} of {}", &[&1, &"x"]), "1 of x");
        assert_eq!(tlf("none", &[]), "none");
    }

    #[test]
    fn every_text_has_korean() {
        let ko: Vec<&str> = KO.iter().map(|(ja, _)| *ja).collect();
        for (ja, _) in EN {
            assert!(ko.contains(ja), "no Korean for {ja}");
        }
        for (ja, k) in KO {
            assert_eq!(ja.matches("{}").count(), k.matches("{}").count(), "{ja}");
        }
    }
}
