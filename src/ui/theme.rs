//! Sistem tema visual Simpan untuk `egui` (AlurStudio Dark Cyan & Light).
//!
//! Palet Gelap: Canvas `#1C1C1C`, Panel `#262626`, Elevated `#303030`, Aksen Cyan `#00C1CD`.
//! Palet Terang: Canvas `#F4F5F7`, Panel `#FFFFFF`, Elevated `#F9FAFB`, Aksen Cyan `#00A5B0`.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Shadow, Stroke, Style, TextStyle, Visuals,
};

use crate::core::models::Platform;

/// Mode tema antarmuka Simpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn from_setting(pref: Option<&str>) -> Self {
        match pref.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("light") | Some("terang") => ThemeMode::Light,
            _ => ThemeMode::Dark,
        }
    }

    pub const fn as_setting_str(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    pub const fn label_id(self) -> &'static str {
        match self {
            ThemeMode::Dark => "gelap",
            ThemeMode::Light => "terang",
        }
    }
}

/// Token warna konsisten lintas seluruh komponen `egui`.
#[derive(Debug, Clone, Copy)]
pub struct SimpanPalette {
    pub mode: ThemeMode,
    pub bg_canvas: Color32,
    pub surface: Color32,
    pub surface_subtle: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub border: Color32,
    pub border_input: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_active: Color32,
    pub accent_fg: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub backdrop: Color32,
}

impl SimpanPalette {
    pub fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg_canvas: Color32::from_rgb(0x1C, 0x1C, 0x1C),
            surface: Color32::from_rgb(0x26, 0x26, 0x26),
            surface_subtle: Color32::from_rgb(0x30, 0x30, 0x30),
            surface_hover: Color32::from_rgb(0x3B, 0x3B, 0x3B),
            surface_active: Color32::from_rgb(0x43, 0x43, 0x46),
            border: Color32::from_rgb(0x34, 0x34, 0x38),
            border_input: Color32::from_rgb(0x3E, 0x3E, 0x42),
            border_strong: Color32::from_rgb(0x4F, 0x4F, 0x4F),
            text_primary: Color32::from_rgb(0xE8, 0xE8, 0xEC),
            text_secondary: Color32::from_rgb(0xD0, 0xD0, 0xD5),
            text_muted: Color32::from_rgb(0x86, 0x86, 0x8C),
            accent: Color32::from_rgb(0x00, 0xC1, 0xCD),
            accent_hover: Color32::from_rgb(0x19, 0xCE, 0xD9),
            accent_active: Color32::from_rgb(0x00, 0xA5, 0xB0),
            accent_fg: Color32::WHITE,
            accent_soft: Color32::from_rgba_unmultiplied(0x00, 0xC1, 0xCD, 36),
            success: Color32::from_rgb(0x22, 0xC5, 0x5E),
            success_soft: Color32::from_rgba_unmultiplied(0x22, 0xC5, 0x5E, 40),
            warning: Color32::from_rgb(0xF5, 0x9E, 0x0B),
            warning_soft: Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 40),
            danger: Color32::from_rgb(0xF8, 0x71, 0x71),
            danger_soft: Color32::from_rgba_unmultiplied(0xF8, 0x71, 0x71, 42),
            backdrop: Color32::from_rgba_unmultiplied(0, 0, 0, 165),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg_canvas: Color32::from_rgb(0xF4, 0xF5, 0xF7),
            surface: Color32::WHITE,
            surface_subtle: Color32::from_rgb(0xF9, 0xFA, 0xFB),
            surface_hover: Color32::from_rgb(0xF3, 0xF4, 0xF6),
            surface_active: Color32::from_rgb(0xE5, 0xE7, 0xEB),
            border: Color32::from_rgb(0xE5, 0xE7, 0xEB),
            border_input: Color32::from_rgb(0xD1, 0xD5, 0xDB),
            border_strong: Color32::from_rgb(0xCB, 0xD5, 0xE1),
            text_primary: Color32::from_rgb(0x18, 0x18, 0x1B),
            text_secondary: Color32::from_rgb(0x52, 0x52, 0x5B),
            text_muted: Color32::from_rgb(0x71, 0x71, 0x7A),
            accent: Color32::from_rgb(0x00, 0xA5, 0xB0),
            accent_hover: Color32::from_rgb(0x00, 0x8E, 0x98),
            accent_active: Color32::from_rgb(0x00, 0x77, 0x80),
            accent_fg: Color32::WHITE,
            accent_soft: Color32::from_rgba_unmultiplied(0x00, 0xA5, 0xB0, 30),
            success: Color32::from_rgb(0x16, 0xA3, 0x4A),
            success_soft: Color32::from_rgb(0xDC, 0xFC, 0xE7),
            warning: Color32::from_rgb(0xD9, 0x77, 0x06),
            warning_soft: Color32::from_rgb(0xFE, 0xF3, 0xC7),
            danger: Color32::from_rgb(0xDC, 0x26, 0x26),
            danger_soft: Color32::from_rgb(0xFE, 0xE2, 0xE2),
            backdrop: Color32::from_rgba_unmultiplied(15, 23, 42, 110),
        }
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    /// Warna ciri khas masing-masing dari 7 platform publik Simpan.
    pub const fn platform_color(&self, platform: Platform) -> Color32 {
        match platform {
            Platform::TikTok => Color32::from_rgb(0xFF, 0x2C, 0x55),
            Platform::YouTube => Color32::from_rgb(0xFF, 0x00, 0x33),
            Platform::Instagram => Color32::from_rgb(0xE1, 0x30, 0x6C),
            Platform::Facebook => Color32::from_rgb(0x18, 0x77, 0xF2),
            Platform::X => match self.mode {
                ThemeMode::Dark => Color32::from_rgb(0xE4, 0xE4, 0xE7),
                ThemeMode::Light => Color32::from_rgb(0x18, 0x18, 0x1B),
            },
            Platform::Pinterest => Color32::from_rgb(0xE6, 0x00, 0x23),
            Platform::Threads => match self.mode {
                ThemeMode::Dark => Color32::from_rgb(0xA1, 0xA1, 0xAA),
                ThemeMode::Light => Color32::from_rgb(0x27, 0x27, 0x2A),
            },
        }
    }
}

/// Memuat font native sistem operasi langsung dari disk (0 byte tertanam di biner)
/// agar aplikasi super ramping dan tetap menampilkan tipografi asli OS yang tajam.
pub fn install_system_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::empty();

    #[cfg(target_os = "windows")]
    let (prop_candidates, symbol_candidates, mono_candidates): (
        Vec<PathBuf>,
        Vec<PathBuf>,
        Vec<PathBuf>,
    ) = {
        let fonts_dir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("Fonts");
        (
            vec![
                fonts_dir.join("segoeui.ttf"),
                fonts_dir.join("arial.ttf"),
                fonts_dir.join("tahoma.ttf"),
            ],
            // Seluruh ikon Simpan digambar vektor via `egui::Painter` dan semua karakter UI
            // sudah tersedia di `segoeui.ttf` (0,92 MB), sehingga tidak perlu memuat
            // `seguisym.ttf` (2,4 MB) yang membebani RAM.
            Vec::new(),
            vec![fonts_dir.join("consola.ttf"), fonts_dir.join("lucon.ttf")],
        )
    };

    #[cfg(target_os = "macos")]
    let (prop_candidates, symbol_candidates, mono_candidates): (
        Vec<PathBuf>,
        Vec<PathBuf>,
        Vec<PathBuf>,
    ) = (
        vec![
            PathBuf::from("/System/Library/Fonts/SFNS.ttf"),
            PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
            PathBuf::from("/System/Library/Fonts/Supplemental/Verdana.ttf"),
        ],
        vec![PathBuf::from(
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
        )],
        vec![
            PathBuf::from("/System/Library/Fonts/SFNSMono.ttf"),
            PathBuf::from("/System/Library/Fonts/Supplemental/Courier New.ttf"),
        ],
    );

    #[cfg(target_os = "android")]
    let (prop_candidates, symbol_candidates, mono_candidates): (
        Vec<PathBuf>,
        Vec<PathBuf>,
        Vec<PathBuf>,
    ) = (
        vec![
            PathBuf::from("/system/fonts/Roboto-Regular.ttf"),
            PathBuf::from("/system/fonts/NotoSans-Regular.ttf"),
            PathBuf::from("/system/fonts/DroidSans.ttf"),
        ],
        Vec::new(),
        vec![
            PathBuf::from("/system/fonts/DroidSansMono.ttf"),
            PathBuf::from("/system/fonts/RobotoMono-Regular.ttf"),
        ],
    );

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "android")
    ))]
    let (prop_candidates, symbol_candidates, mono_candidates): (
        Vec<PathBuf>,
        Vec<PathBuf>,
        Vec<PathBuf>,
    ) = (
        vec![
            PathBuf::from("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
            PathBuf::from("/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        ],
        vec![PathBuf::from(
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        )],
        vec![
            PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf"),
            PathBuf::from("/usr/share/fonts/truetype/ubuntu/UbuntuMono-R.ttf"),
            PathBuf::from("/usr/share/fonts/TTF/DejaVuSansMono.ttf"),
        ],
    );

    if let Some(bytes) = prop_candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    {
        fonts
            .font_data
            .insert("sys_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("sys_ui".to_owned());
    }

    if let Some(bytes) = symbol_candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    {
        fonts
            .font_data
            .insert("sys_sym".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("sys_sym".to_owned());
    }

    if let Some(bytes) = mono_candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    {
        fonts
            .font_data
            .insert("sys_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("sys_mono".to_owned());
    }

    // Pastikan Monospace selalu punya fallback ke font UI utama & simbol
    if fonts.font_data.contains_key("sys_ui") {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("sys_ui".to_owned());
    }
    if fonts.font_data.contains_key("sys_sym") {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("sys_sym".to_owned());
    }

    ctx.set_fonts(fonts);
}

/// Menerapkan palet & tipografi Simpan ke `egui::Context`.
pub fn apply_simpan_theme(ctx: &Context, mode: ThemeMode) -> SimpanPalette {
    let p = SimpanPalette::for_mode(mode);

    let mut style = Style {
        visuals: match mode {
            ThemeMode::Dark => Visuals::dark(),
            ThemeMode::Light => Visuals::light(),
        },
        ..Style::default()
    };

    let v = &mut style.visuals;
    v.panel_fill = p.bg_canvas;
    v.window_fill = p.surface;
    v.faint_bg_color = p.surface_subtle;
    v.extreme_bg_color = p.surface_subtle;
    v.override_text_color = Some(p.text_primary);
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;

    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);

    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_shadow = Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(if mode == ThemeMode::Dark { 140 } else { 42 }),
    };

    // Gaya widget modern dengan sudut membulat lembut
    v.widgets.noninteractive.bg_fill = p.surface;
    v.widgets.noninteractive.weak_bg_fill = p.surface_subtle;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    v.widgets.inactive.bg_fill = p.surface_subtle;
    v.widgets.inactive.weak_bg_fill = p.surface_subtle;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_input);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);

    v.widgets.hovered.bg_fill = p.surface_hover;
    v.widgets.hovered.weak_bg_fill = p.surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = p.surface_active;
    v.widgets.active.weak_bg_fill = p.surface_active;
    v.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.active.corner_radius = CornerRadius::same(8);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = p.surface_hover;
    v.widgets.open.weak_bg_fill = p.surface_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    v.widgets.open.corner_radius = CornerRadius::same(8);

    // Tipografi bersih dan proporsional
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.5));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(17.5));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.0));

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size = egui::vec2(32.0, 32.0);
    #[cfg(target_os = "android")]
    {
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 3.0,
            floating_width: 2.5,
            floating_allocated_width: 0.0,
            handle_min_length: 28.0,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_handle_opacity: 0.42,
            interact_handle_opacity: 0.58,
            ..egui::style::ScrollStyle::floating()
        };
        ctx.options_mut(|o| {
            o.input_options.max_click_dist = 8.0;
        });
    }
    #[cfg(not(target_os = "android"))]
    {
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;
    }

    let egui_theme = match mode {
        ThemeMode::Dark => egui::Theme::Dark,
        ThemeMode::Light => egui::Theme::Light,
    };
    ctx.set_theme(egui_theme);
    ctx.set_style_of(egui_theme, style);
    p
}

/// Frame kartu mengambang utama (toolbar, kartu unduhan, save bar).
pub fn card_frame(p: &SimpanPalette) -> Frame {
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Frame pil status ringkas di bawah toolbar (kapsul tepat 30 px persis `MainPage.xbf` Video+Downloader:
/// `BorderThickness=1`, `Padding=12,6,12,6`, `CornerRadius=14`).
pub fn pill_frame(p: &SimpanPalette, is_warning: bool) -> Frame {
    let border = if is_warning {
        Color32::from_rgba_unmultiplied(p.warning.r(), p.warning.g(), p.warning.b(), 120)
    } else {
        p.border
    };
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(12, 6))
}

/// Frame modal melayang dengan bayangan halus dan padding rapi.
pub fn modal_frame(p: &SimpanPalette) -> Frame {
    #[cfg(target_os = "android")]
    {
        let _ = p;
        return Frame::NONE
            .fill(Color32::from_rgb(0x13, 0x16, 0x1C))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x5E, 0x68, 0x7C)))
            .corner_radius(CornerRadius::same(24))
            .inner_margin(Margin::same(18))
            .shadow(Shadow {
                offset: [0, 14],
                blur: 32,
                spread: 0,
                color: Color32::from_black_alpha(190),
            });
    }

    #[cfg(not(target_os = "android"))]
    Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
        .shadow(Shadow {
            offset: [0, 18],
            blur: 42,
            spread: 0,
            color: Color32::from_black_alpha(if p.mode == ThemeMode::Dark { 175 } else { 55 }),
        })
}

/// Frame sekunder untuk kotak kode/status/grup di dalam modal.
pub fn subtle_box_frame(p: &SimpanPalette) -> Frame {
    Frame::NONE
        .fill(p.surface_subtle)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
}
