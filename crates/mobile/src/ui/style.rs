//! Sizes, colours and fonts of the phone screens.

use std::sync::Arc;

use egui::Color32;
use soundpuff_core::themes;

/// The bottom tabs' height (points; Android's usual 56 dp).
pub const TAB_H: f32 = 56.0;
/// The mini player's height.
pub const MINI_H: f32 = 58.0;
/// Anything tapped is at least this tall (Android's 48 dp).
pub const TOUCH: f32 = 48.0;
/// A track row's height and its cover's side.
pub const ROW_H: f32 = 60.0;
pub const PAD: f32 = 16.0;
/// The spacing steps everything is laid out on.
pub const S_XS: f32 = 4.0;
pub const S_S: f32 = 8.0;
pub const S_M: f32 = 12.0;
pub const S_L: f32 = 24.0;
/// A home shelf's cover side.
pub const CARD: f32 = 140.0;

pub fn rgb(c: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

pub fn accent() -> Color32 {
    let a = themes::current().accent;
    Color32::from_rgb((a >> 16) as u8, (a >> 8) as u8, a as u8)
}

pub fn text() -> Color32 {
    rgb(themes::current().text)
}

pub fn dim() -> Color32 {
    rgb(themes::current().dim)
}

pub fn faint() -> Color32 {
    rgb(themes::current().faint)
}

/// The theme's colours on egui's own widgets (text fields, scroll bars).
pub fn visuals(ctx: &egui::Context) {
    let t = themes::current();
    let mut v = if t.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = rgb(t.bg);
    v.window_fill = rgb(t.menu);
    v.extreme_bg_color = rgb(t.menu);
    v.override_text_color = Some(rgb(t.text));
    v.selection.bg_fill = accent();
    v.widgets.inactive.weak_bg_fill = rgb(t.menu);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 4.0;
        s.spacing.interact_size.y = TOUCH;
        s.spacing.button_padding = egui::vec2(14.0, 10.0);
    });
}

/// Japanese and Korean from the phone's own fonts (not shipped in the app: they're large).
pub fn fonts(ctx: &egui::Context) {
    // As Android's own text: Roboto for Latin, the CJK font next, then every other font the
    // system has, so symbols, styled letters and other scripts find a glyph somewhere (as
    // the official app's text does). All mapped, not read: only the glyphs drawn take memory.
    let mut fonts = egui::FontDefinitions::default();
    let map = |path: &str| -> Option<&'static [u8]> {
        // The simulator's system files sit under its runtime root, not the Mac's /System.
        #[cfg(target_os = "ios")]
        let path = &format!("{}{path}", std::env::var("SIMULATOR_ROOT").unwrap_or_default());
        let file = std::fs::File::open(path).ok()?;
        // Safety: system fonts don't change while the app runs.
        let m = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        // Only what egui can read (it uses skrifa): which fonts a phone has, and in what
        // form, differs by iOS version, and one it can't read would stop the app.
        skrifa::FontRef::from_index(&m[..], 0).ok()?;
        Some(Box::leak(Box::new(m)))
    };
    let mut order: Vec<String> = Vec::new();
    #[cfg(target_os = "ios")]
    let (first, cjk) = (["/System/Library/Fonts/Core/SFUI.ttf"], ["/System/Library/Fonts/Core/HiraginoKakuGothic.ttc", "/System/Library/Fonts/Core/AppleSDGothicNeo.ttc"]);
    #[cfg(not(target_os = "ios"))]
    let first = ["/system/fonts/Roboto-Regular.ttf"];
    #[cfg(not(target_os = "ios"))]
    let cjk = ["/system/fonts/NotoSansCJK-Regular.ttc", "/system/fonts/NotoSansJP-Regular.otf", "/system/fonts/DroidSansFallback.ttf", "/system/fonts/NotoSansKR-Regular.otf"];
    for path in first {
        if let Some(b) = map(path) {
            fonts.font_data.insert(path.into(), Arc::new(sf(egui::FontData::from_static(b), 400.0)));
            order.push(path.into());
        }
    }
    // One CJK font is enough.
    let mut cjk_name = None;
    for path in cjk {
        if let Some(b) = map(path) {
            let mut d = egui::FontData::from_static(b);
            // iOS: the collection opens on W1, a hairline; the system's own Japanese is W3.
            #[cfg(target_os = "ios")]
            if path.contains("Hiragino") && skrifa::FontRef::from_index(b, HIRAGINO_W3).is_ok() {
                d.index = HIRAGINO_W3;
                d = d.tweak(hiragino_shift());
            }
            fonts.font_data.insert(path.into(), Arc::new(d));
            order.push(path.into());
            cjk_name = Some(path.to_string());
            break;
        }
    }
    // The rest: regular faces only (not bold, italic or the emoji fonts, which are drawn as
    // pictures instead), in name order so the result is the same each start.
    #[cfg(not(target_os = "ios"))]
    let mut rest: Vec<String> = std::fs::read_dir("/system/fonts")
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    #[cfg(not(target_os = "ios"))]
    rest.sort();
    // iOS: Core Text falls back across every system font, so the official app never shows a
    // box; the same folders here, symbol fonts first (dingbats, crosses, stars and the like).
    #[cfg(target_os = "ios")]
    let rest: Vec<String> = {
        let root = std::env::var("SIMULATOR_ROOT").unwrap_or_default();
        let mut all = vec!["/System/Library/Fonts/Core/AppleSymbols.ttf".to_string(), "/System/Library/Fonts/Core/ZapfDingbats.ttf".to_string()];
        for dir in ["Core", "UnicodeSupport", "LanguageSupport", "CoreAddition", "CoreUI"] {
            let dir = format!("/System/Library/Fonts/{dir}");
            let mut names: Vec<String> = std::fs::read_dir(format!("{root}{dir}"))
                .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
                .unwrap_or_default();
            names.sort();
            all.extend(names.into_iter().map(|n| format!("{dir}/{n}")));
        }
        all
    };
    for path in rest {
        let name = path.rsplit('/').next().unwrap_or("").to_string();
        #[cfg(not(target_os = "ios"))]
        let regular = name.contains("Regular") && !name.contains("Italic") && !name.contains("Emoji") && (name.ends_with(".ttf") || name.ends_with(".otf"));
        #[cfg(target_os = "ios")]
        let regular = ["Bold", "bold", "Bol.", "Italic", "Ita.", "Emoji", "Light", "Black"].iter().all(|w| !name.contains(w)) && [".ttf", ".ttc", ".otf"].iter().any(|e| name.ends_with(e));
        if !regular || order.contains(&path) {
            continue;
        }
        if let Some(b) = map(&path) {
            fonts.font_data.insert(path.clone(), Arc::new(egui::FontData::from_static(b)));
            order.push(path);
        }
    }
    // egui's own fonts last (they hold its few UI symbols).
    for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let builtin = fonts.families.get(&fam).cloned().unwrap_or_default();
        let mut list = order.clone();
        list.extend(builtin);
        fonts.families.insert(fam, list);
    }
    // Bold, for titles: the system's bold Latin face, then the same fallbacks (phones carry no
    // bold CJK font).
    let mut bold_fam = Vec::new();
    if let Some(b) = map("/system/fonts/DroidSans-Bold.ttf") {
        fonts.font_data.insert("bold".into(), Arc::new(egui::FontData::from_static(b)));
        bold_fam.push("bold".to_string());
    }
    // iOS, as its own bold text: SF at weight 700 for Latin, then Hiragino W6 for Japanese.
    #[cfg(target_os = "ios")]
    {
        if let Some(b) = map("/System/Library/Fonts/Core/SFUI.ttf") {
            fonts.font_data.insert("bold".into(), Arc::new(sf(egui::FontData::from_static(b), 700.0)));
            bold_fam.push("bold".to_string());
        }
        if let Some(b) = map("/System/Library/Fonts/Core/HiraginoKakuGothic.ttc") {
            let mut d = egui::FontData::from_static(b);
            // (Older iOS may lack that face: the regular one, then.)
            d.index = [HIRAGINO_W6, HIRAGINO_W3, 0].into_iter().find(|i| skrifa::FontRef::from_index(b, *i).is_ok()).unwrap_or(0);
            d = d.tweak(hiragino_shift());
            fonts.font_data.insert("bold-cjk".into(), Arc::new(d));
            bold_fam.push("bold-cjk".to_string());
        }
    }
    let _ = cjk_name;
    bold_fam.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(egui::FontFamily::Name("bold".into()), bold_fam);
    ctx.set_fonts(fonts);
}

/// Faces in iOS's HiraginoKakuGothic.ttc: "Hiragino Sans W3" and "W6" (face 0 is W1).
#[cfg(target_os = "ios")]
const HIRAGINO_W3: u32 = 4;
#[cfg(target_os = "ios")]
const HIRAGINO_W6: u32 = 15;
/// Hiragino sits high next to SF; this lowers it onto the same baseline, as Core Text does.
#[cfg(target_os = "ios")]
fn hiragino_shift() -> egui::FontTweak {
    egui::FontTweak { y_offset_factor: 0.15, ..Default::default() }
}

/// SF (a variable font) at `weight`, in its cut for text sizes: left alone it opens on the
/// display cut (opsz 28), drawn for big titles, which sets small text too tight and thin.
/// Other fonts have no such axes and ignore this.
fn sf(d: egui::FontData, weight: f32) -> egui::FontData {
    let tweak = egui::FontTweak { coords: egui::epaint::text::VariationCoords::new([("wght", weight), ("opsz", 17.0)]), ..Default::default() };
    d.tweak(tweak)
}

/// The bold face at `size` (see `fonts`).
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("bold".into()))
}
