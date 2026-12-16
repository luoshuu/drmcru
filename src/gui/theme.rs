use crate::cli::ThemePreference;
use gpui_kit::component::{Theme, ThemeConfig, ThemeConfigColors, ThemeMode};
use gpui_kit::{App, SharedString};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedTheme {
    pub(crate) source_label: String,
    pub(crate) mode: ThemeMode,
    pub(crate) radius: usize,
    pub(crate) palette: Palette,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Palette {
    pub(crate) background: String,
    pub(crate) surface: String,
    pub(crate) surface_elevated: String,
    pub(crate) sidebar: String,
    pub(crate) foreground: String,
    pub(crate) muted_foreground: String,
    pub(crate) border: String,
    pub(crate) accent: String,
    pub(crate) accent_foreground: String,
    pub(crate) selection: String,
    pub(crate) success: String,
    pub(crate) warning: String,
    pub(crate) danger: String,
    pub(crate) info: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OmarchyColors {
    pub(crate) mode: Option<ThemeMode>,
    pub(crate) background: Option<String>,
    pub(crate) dark_background: Option<String>,
    pub(crate) darker_background: Option<String>,
    pub(crate) lighter_background: Option<String>,
    pub(crate) foreground: Option<String>,
    pub(crate) dark_foreground: Option<String>,
    pub(crate) light_foreground: Option<String>,
    pub(crate) accent: Option<String>,
    pub(crate) selection: Option<String>,
    pub(crate) muted: Option<String>,
    pub(crate) red: Option<String>,
    pub(crate) yellow: Option<String>,
    pub(crate) green: Option<String>,
    pub(crate) cyan: Option<String>,
    pub(crate) blue: Option<String>,
}

pub(crate) fn apply_theme(preference: ThemePreference, cx: &mut App) -> ResolvedTheme {
    apply_resolved_theme(
        preference,
        read_omarchy_colors_from_env().as_ref(),
        detect_hyprland_rounding(),
        cx,
    )
}

pub(crate) fn apply_resolved_theme(
    preference: ThemePreference,
    omarchy: Option<&OmarchyColors>,
    hyprland_rounding: Option<usize>,
    cx: &mut App,
) -> ResolvedTheme {
    let resolved = resolve_theme(preference, omarchy, hyprland_rounding);
    let config = Rc::new(resolved.to_theme_config());
    Theme::update(cx, |theme| {
        theme.apply_config(&config);
    });
    resolved
}

pub(crate) fn omarchy_colors_snapshot() -> Option<String> {
    let path = omarchy_colors_path()?;
    fs::read_to_string(path).ok()
}

fn omarchy_colors_path() -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from)?;
    omarchy_colors_path_for_home(&home)
}

fn omarchy_colors_path_for_home(home: &Path) -> Option<PathBuf> {
    let state_path = home.join(".local/state/omarchy/current/theme/colors.toml");
    if state_path.is_file() {
        return Some(state_path);
    }
    let config_path = home.join(".config/omarchy/current/theme/colors.toml");
    if config_path.is_file() {
        return Some(config_path);
    }
    None
}

fn read_omarchy_colors_from_env() -> Option<OmarchyColors> {
    let raw = omarchy_colors_snapshot()?;
    parse_omarchy_colors(&raw)
}

pub(crate) fn detect_hyprland_rounding() -> Option<usize> {
    env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let output = Command::new("hyprctl")
        .args(["-j", "getoption", "decoration:rounding"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let value = parsed.get("int")?.as_i64()?;
    usize::try_from(value).ok().map(|radius| radius.min(16))
}

pub(crate) fn resolve_theme(
    preference: ThemePreference,
    omarchy: Option<&OmarchyColors>,
    hyprland_rounding: Option<usize>,
) -> ResolvedTheme {
    let radius = hyprland_rounding.unwrap_or(6);

    if let Some(colors) = omarchy {
        let omarchy_mode = colors.inferred_mode();
        let use_omarchy = match preference {
            ThemePreference::Auto => true,
            ThemePreference::Dark => omarchy_mode == ThemeMode::Dark,
            ThemePreference::Light => omarchy_mode == ThemeMode::Light,
        };
        if use_omarchy {
            let palette = palette_from_omarchy(colors, omarchy_mode);
            let mode_name = if omarchy_mode == ThemeMode::Light {
                "Light"
            } else {
                "Dark"
            };
            return ResolvedTheme {
                source_label: format!("Omarchy ({mode_name})"),
                mode: omarchy_mode,
                radius,
                palette,
            };
        }
    }

    match preference {
        ThemePreference::Light => ResolvedTheme {
            source_label: "Light".to_string(),
            mode: ThemeMode::Light,
            radius,
            palette: default_light_palette(),
        },
        ThemePreference::Auto | ThemePreference::Dark => ResolvedTheme {
            source_label: "Dark".to_string(),
            mode: ThemeMode::Dark,
            radius,
            palette: default_dark_palette(),
        },
    }
}

impl ResolvedTheme {
    pub(crate) fn to_theme_config(&self) -> ThemeConfig {
        let p = &self.palette;
        let mut colors = ThemeConfigColors::default();
        let background = SharedString::from(p.background.clone());
        let surface = SharedString::from(p.surface.clone());
        let surface_elevated = SharedString::from(p.surface_elevated.clone());
        let sidebar = SharedString::from(p.sidebar.clone());
        let foreground = SharedString::from(p.foreground.clone());
        let muted_foreground = SharedString::from(p.muted_foreground.clone());
        let border = SharedString::from(p.border.clone());
        let accent = SharedString::from(p.accent.clone());
        let accent_foreground = SharedString::from(p.accent_foreground.clone());
        let selection = SharedString::from(p.selection.clone());

        colors.background = Some(background.clone());
        colors.foreground = Some(foreground.clone());
        colors.border = Some(border.clone());
        colors.input = Some(border.clone());
        colors.ring = Some(accent.clone());
        colors.caret = Some(accent.clone());
        colors.primary = Some(accent.clone());
        colors.primary_foreground = Some(accent_foreground.clone());
        colors.secondary = Some(surface_elevated.clone());
        colors.secondary_foreground = Some(foreground.clone());
        colors.accent = Some(selection.clone());
        colors.accent_foreground = Some(foreground.clone());
        colors.muted = Some(surface.clone());
        colors.muted_foreground = Some(muted_foreground.clone());
        colors.popover = Some(surface.clone());
        colors.popover_foreground = Some(foreground.clone());
        colors.sidebar = Some(sidebar.clone());
        colors.sidebar_foreground = Some(foreground.clone());
        colors.sidebar_border = Some(border.clone());
        colors.sidebar_accent = Some(selection.clone());
        colors.sidebar_accent_foreground = Some(foreground.clone());
        colors.sidebar_primary = Some(accent.clone());
        colors.sidebar_primary_foreground = Some(accent_foreground);
        colors.list = Some(background);
        colors.list_even = Some(surface.clone());
        colors.list_head = Some(surface.clone());
        colors.list_active = Some(selection.clone());
        colors.list_active_border = Some(accent.clone());
        colors.list_hover = Some(surface_elevated);
        colors.selection = Some(selection);
        colors.title_bar = Some(sidebar.clone());
        colors.title_bar_border = Some(border.clone());
        colors.status_bar = Some(sidebar);
        colors.status_bar_border = Some(border);
        colors.group_box = Some(surface);
        colors.group_box_foreground = Some(foreground);
        colors.group_box_title_foreground = Some(muted_foreground);
        colors.progress_bar = Some(accent);
        colors.success = Some(SharedString::from(p.success.clone()));
        colors.warning = Some(SharedString::from(p.warning.clone()));
        colors.danger = Some(SharedString::from(p.danger.clone()));
        colors.info = Some(SharedString::from(p.info.clone()));

        let mut config = ThemeConfig::default();
        config.name = SharedString::from(format!("drmcru {}", self.source_label));
        config.mode = self.mode;
        config.radius = Some(self.radius);
        config.radius_lg = Some(self.radius.saturating_add(2).min(18));
        config.colors = colors;
        config
    }
}

impl OmarchyColors {
    pub(crate) fn inferred_mode(&self) -> ThemeMode {
        if let Some(mode) = self.mode {
            return mode;
        }
        if let Some(bg) = self.background.as_deref()
            && relative_luminance(bg).is_some_and(|lum| lum > 0.45)
        {
            return ThemeMode::Light;
        }
        ThemeMode::Dark
    }
}

pub(crate) fn parse_omarchy_colors(contents: &str) -> Option<OmarchyColors> {
    let mut values = BTreeMap::new();
    for raw_line in contents.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((key, rest)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = parse_toml_string_value(rest.trim());
        if let Some(value) = value {
            values.insert(key.to_string(), value);
        }
    }

    if values.is_empty() {
        return None;
    }

    let hex = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|key| values.get(*key))
            .and_then(|value| normalize_hex_color(value))
    };

    let mode = values.get("mode").and_then(|value| match value.as_str() {
        "dark" => Some(ThemeMode::Dark),
        "light" => Some(ThemeMode::Light),
        _ => None,
    });

    let colors = OmarchyColors {
        mode,
        background: hex(&["background", "color0"]),
        dark_background: hex(&["dark_background", "darker_background"]),
        darker_background: hex(&["darker_background", "dark_background"]),
        lighter_background: hex(&["lighter_background", "color8"]),
        foreground: hex(&["foreground", "color7"]),
        dark_foreground: hex(&["dark_foreground", "muted", "color8"]),
        light_foreground: hex(&["light_foreground", "color15"]),
        accent: hex(&["accent", "blue", "color4"]),
        selection: hex(&["selection", "lighter_background"]),
        muted: hex(&["muted", "color8"]),
        red: hex(&["red", "color1"]),
        yellow: hex(&["yellow", "color3"]),
        green: hex(&["green", "color2"]),
        cyan: hex(&["cyan", "color6"]),
        blue: hex(&["blue", "color4"]),
    };

    if colors.background.is_none() && colors.accent.is_none() && colors.foreground.is_none() {
        return None;
    }

    Some(colors)
}

fn parse_toml_string_value(raw: &str) -> Option<String> {
    let quote = raw.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = &raw[1..];
    let end = rest.find(quote)?;
    Some(rest[..end].trim().to_string())
}

pub(crate) fn normalize_hex_color(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let hex = trimmed.strip_prefix('#')?;
    if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Some(format!("#{}", hex.to_ascii_lowercase()))
    } else {
        None
    }
}

pub(crate) fn contrasting_foreground(hex: &str) -> &'static str {
    if relative_luminance(hex).is_some_and(|lum| lum > 0.42) {
        "#0c0e14"
    } else {
        "#ffffff"
    }
}

pub(crate) fn relative_luminance(hex: &str) -> Option<f64> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;

    let linearize = |channel: u8| -> f64 {
        let srgb = f64::from(channel) / 255.0;
        if srgb <= 0.03928 {
            srgb / 12.92
        } else {
            ((srgb + 0.055) / 1.055).powf(2.4)
        }
    };

    Some(0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b))
}

fn palette_from_omarchy(colors: &OmarchyColors, mode: ThemeMode) -> Palette {
    let fallback = if mode == ThemeMode::Light {
        default_light_palette()
    } else {
        default_dark_palette()
    };

    let accent = colors.accent.clone().unwrap_or(fallback.accent);
    let accent_foreground = contrasting_foreground(&accent).to_string();
    let background = colors.background.clone().unwrap_or(fallback.background);
    let sidebar = colors.dark_background.clone().unwrap_or(fallback.sidebar);
    let surface = colors.dark_background.clone().unwrap_or(fallback.surface);
    let surface_elevated = colors
        .lighter_background
        .clone()
        .unwrap_or(fallback.surface_elevated);
    let foreground = colors.foreground.clone().unwrap_or(fallback.foreground);
    let muted_foreground = colors
        .dark_foreground
        .clone()
        .or_else(|| colors.light_foreground.clone())
        .unwrap_or(fallback.muted_foreground);
    let border = colors
        .lighter_background
        .clone()
        .or_else(|| colors.muted.clone())
        .unwrap_or(fallback.border);
    let selection = colors.selection.clone().unwrap_or(fallback.selection);

    Palette {
        background,
        surface,
        surface_elevated,
        sidebar,
        foreground,
        muted_foreground,
        border,
        accent,
        accent_foreground,
        selection,
        success: colors.green.clone().unwrap_or(fallback.success),
        warning: colors.yellow.clone().unwrap_or(fallback.warning),
        danger: colors.red.clone().unwrap_or(fallback.danger),
        info: colors
            .cyan
            .clone()
            .or_else(|| colors.blue.clone())
            .unwrap_or(fallback.info),
    }
}

pub(crate) fn default_dark_palette() -> Palette {
    Palette {
        background: "#12151c".to_string(),
        surface: "#181c26".to_string(),
        surface_elevated: "#222836".to_string(),
        sidebar: "#0e1117".to_string(),
        foreground: "#e6edf3".to_string(),
        muted_foreground: "#8b949e".to_string(),
        border: "#2a3140".to_string(),
        accent: "#58a6ff".to_string(),
        accent_foreground: "#0c0e14".to_string(),
        selection: "#26344a".to_string(),
        success: "#3fb950".to_string(),
        warning: "#d29922".to_string(),
        danger: "#f85149".to_string(),
        info: "#56d4dd".to_string(),
    }
}

pub(crate) fn default_light_palette() -> Palette {
    Palette {
        background: "#f6f8fa".to_string(),
        surface: "#ffffff".to_string(),
        surface_elevated: "#eaeef2".to_string(),
        sidebar: "#eef2f6".to_string(),
        foreground: "#1f2328".to_string(),
        muted_foreground: "#59636e".to_string(),
        border: "#d0d7de".to_string(),
        accent: "#0969da".to_string(),
        accent_foreground: "#ffffff".to_string(),
        selection: "#ddf4ff".to_string(),
        success: "#1a7f37".to_string(),
        warning: "#9a6700".to_string(),
        danger: "#cf222e".to_string(),
        info: "#0550ae".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_DARK_OMARCHY: &str = r##"
mode = "dark"
accent = "#89b4fa"
selection = "#45475a"
muted = "#585b70"
background = "#1e1e2e"
dark_background = "#161622"
lighter_background = "#313244"
foreground = "#cdd6f4"
dark_foreground = "#6c7086"
red = "#f38ba8"
yellow = "#f9e2af"
green = "#a6e3a1"
cyan = "#94e2d5"
"##;

    const SAMPLE_LIGHT_OMARCHY: &str = r##"
mode = "light"
accent = "#1e66f5"
selection = "#ccd0da"
background = "#eff1f5"
dark_background = "#e3e4e8"
lighter_background = "#dce0e8"
foreground = "#4c4f69"
dark_foreground = "#9ca0b0"
"##;

    #[test]
    fn parses_omarchy_dark_and_light_colors() {
        let dark = parse_omarchy_colors(SAMPLE_DARK_OMARCHY).expect("dark colors");
        assert_eq!(dark.mode, Some(ThemeMode::Dark));
        assert_eq!(dark.accent.as_deref(), Some("#89b4fa"));
        assert_eq!(dark.background.as_deref(), Some("#1e1e2e"));

        let light = parse_omarchy_colors(SAMPLE_LIGHT_OMARCHY).expect("light colors");
        assert_eq!(light.mode, Some(ThemeMode::Light));
        assert_eq!(light.accent.as_deref(), Some("#1e66f5"));
    }

    #[test]
    fn auto_theme_syncs_omarchy_and_respects_manual_overrides() {
        let light = parse_omarchy_colors(SAMPLE_LIGHT_OMARCHY).unwrap();

        let auto = resolve_theme(ThemePreference::Auto, Some(&light), Some(0));
        assert_eq!(auto.mode, ThemeMode::Light);
        assert_eq!(auto.radius, 0);
        assert_eq!(auto.palette.accent, "#1e66f5");
        assert_eq!(auto.palette.accent_foreground, "#ffffff");

        let forced_dark = resolve_theme(ThemePreference::Dark, Some(&light), None);
        assert_eq!(forced_dark.mode, ThemeMode::Dark);
        assert_eq!(forced_dark.radius, 6);
        assert_eq!(forced_dark.source_label, "Dark");

        let default_dark = resolve_theme(ThemePreference::Auto, None, None);
        assert_eq!(default_dark.mode, ThemeMode::Dark);
        assert_eq!(default_dark.source_label, "Dark");
    }

    #[test]
    fn contrasting_foreground_picks_readable_text_on_accent() {
        assert_eq!(contrasting_foreground("#89b4fa"), "#0c0e14");
        assert_eq!(contrasting_foreground("#1e66f5"), "#ffffff");
        assert_eq!(contrasting_foreground("#ffd60a"), "#0c0e14");
    }

    #[test]
    fn inferred_mode_uses_background_luminance_when_mode_omitted() {
        let light =
            parse_omarchy_colors("background = \"#f5f7fa\"\nforeground = \"#1e2028\"").unwrap();
        assert_eq!(light.inferred_mode(), ThemeMode::Light);

        let dark =
            parse_omarchy_colors("background = \"#161822\"\nforeground = \"#e2e5ef\"").unwrap();
        assert_eq!(dark.inferred_mode(), ThemeMode::Dark);
    }

    #[test]
    fn omarchy_colors_path_prefers_state_over_config() {
        let temp = std::env::temp_dir().join(format!("drmcru-theme-path-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        let state_dir = temp.join(".local/state/omarchy/current/theme");
        let config_dir = temp.join(".config/omarchy/current/theme");
        fs::create_dir_all(&state_dir).unwrap();
        fs::create_dir_all(&config_dir).unwrap();
        let config_file = config_dir.join("colors.toml");
        fs::write(&config_file, "background = \"#111111\"\n").unwrap();
        assert_eq!(
            omarchy_colors_path_for_home(&temp).as_deref(),
            Some(config_file.as_path())
        );

        let state_file = state_dir.join("colors.toml");
        fs::write(&state_file, "background = \"#222222\"\n").unwrap();
        assert_eq!(
            omarchy_colors_path_for_home(&temp).as_deref(),
            Some(state_file.as_path())
        );
        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn resolves_radius_clamping_and_rejects_malformed_toml_or_hex() {
        let resolved = resolve_theme(ThemePreference::Auto, None, Some(42));
        assert_eq!(resolved.radius, 42);
        assert_eq!(resolved.to_theme_config().radius_lg, Some(18));

        assert!(parse_omarchy_colors("not a valid line\n# comment only").is_none());
        assert!(parse_omarchy_colors("background = \"#xyz123\"\n").is_none());
        assert!(normalize_hex_color("#AABBCC").as_deref() == Some("#aabbcc"));
        assert!(normalize_hex_color("#123").is_none());
    }
}
