//! The app's own text in Japanese (the source) or English. `tl("日本語")` is the text in
//! the language picked; a message with values is `tlf(tl("…{}…"), &[&a])`. What
//! SoundCloud sends (titles, names) stays as it comes. The language can change while the
//! app runs: every frame asks again.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Language setting: as Windows is set, or one of the two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    System,
    Ja,
    En,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::System, Lang::Ja, Lang::En];
    pub fn code(self) -> &'static str {
        match self {
            Lang::System => "system",
            Lang::Ja => "ja",
            Lang::En => "en",
        }
    }
    pub fn from_code(s: &str) -> Lang {
        match s.trim() {
            "ja" => Lang::Ja,
            "en" => Lang::En,
            _ => Lang::System,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Lang::System => tl("デバイスに合わせる"),
            Lang::Ja => "日本語",
            Lang::En => "English",
        }
    }
}

/// Makes `lang` the one shown.
pub fn set(lang: Lang) {
    let en = match lang {
        Lang::Ja => false,
        Lang::En => true,
        Lang::System => !system_is_japanese(),
    };
    ENGLISH.store(en, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

#[cfg(windows)]
fn system_is_japanese() -> bool {
    // LANGID's low 10 bits are the primary language; 0x11 is Japanese.
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x11 }
}

#[cfg(not(windows))]
fn system_is_japanese() -> bool {
    std::env::var("LANG").is_ok_and(|l| l.starts_with("ja"))
}

/// `ja` in the language shown.
pub fn tl(ja: &'static str) -> &'static str {
    if !english() {
        return ja;
    }
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| EN.iter().copied().collect()).get(ja).copied().unwrap_or(ja)
}

/// The Japanese source of `shown` (text `tl` gave), for code that acts on a label.
pub fn source(shown: &str) -> &str {
    if !english() {
        return shown;
    }
    EN.iter().find(|(_, en)| *en == shown).map_or(shown, |(ja, _)| ja)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fills_in_order() {
        assert_eq!(tlf("{} of {}", &[&1, &"x"]), "1 of x");
        assert_eq!(tlf("none", &[]), "none");
    }
}
