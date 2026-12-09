mod editors;
mod shell;
pub(crate) mod theme;
pub(crate) mod timing_visuals;

use crate::cli::{LaunchOptions, ThemePreference};
use crate::models::Monitor;
use anyhow::{Result, bail};
use gpui_kit::{AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use std::env;
use std::path::Path;
use std::time::Duration;

pub fn preflight_gui() -> Result<()> {
    let wayland = env::var_os("WAYLAND_DISPLAY").filter(|value| !value.is_empty());
    let x11 = env::var_os("DISPLAY").filter(|value| !value.is_empty());
    let has_vulkan_icd = detect_vulkan_icd();
    preflight_gui_with(wayland.is_some(), x11.is_some(), has_vulkan_icd)
}

fn preflight_gui_with(has_wayland: bool, has_x11: bool, has_vulkan_icd: bool) -> Result<()> {
    if !has_wayland && !has_x11 {
        bail!("no Wayland or X11 display server detected (WAYLAND_DISPLAY/DISPLAY unset)");
    }
    if !has_vulkan_icd {
        bail!("no Vulkan ICD manifest detected for GPUI hardware rendering");
    }
    Ok(())
}

fn detect_vulkan_icd() -> bool {
    for var in ["VK_DRIVER_FILES", "VK_ICD_FILENAMES"] {
        if let Some(value) = env::var_os(var)
            && !value.is_empty()
        {
            return true;
        }
    }

    [
        "/usr/share/vulkan/icd.d",
        "/etc/vulkan/icd.d",
        "/usr/local/share/vulkan/icd.d",
    ]
    .iter()
    .any(|dir| directory_has_json(Path::new(dir)))
}

fn directory_has_json(dir: &Path) -> bool {
    std::fs::read_dir(dir).ok().is_some_and(|entries| {
        entries.flatten().any(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
    })
}

pub fn run(monitors: Vec<Monitor>, options: LaunchOptions) -> Result<()> {
    let title = if options.demo {
        "drmcru — Demo"
    } else {
        "drmcru"
    };

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let initial_theme = theme::apply_theme(options.theme, cx);

        let window_bounds =
            WindowBounds::Windowed(Bounds::centered(None, size(px(1240.0), px(780.0)), cx));
        let window_options = WindowOptions {
            window_bounds: Some(window_bounds),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(860.0), px(560.0))),
            app_id: Some("drmcru".to_string()),
            ..Default::default()
        };

        let (_, shell_entity) = gpui_kit::open_window(window_options, cx, |window, cx| {
            cx.new(|cx| {
                shell::DrmcruShell::new(
                    monitors,
                    options.demo,
                    options.theme,
                    initial_theme.source_label.clone(),
                    window,
                    cx,
                )
            })
        })
        .expect("failed to open drmcru GUI window");

        // Watch Omarchy theme changes and poll async pkexec install completion.
        let mut last_omarchy = theme::omarchy_colors_snapshot();
        let mut last_rounding = theme::detect_hyprland_rounding();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;

                let mut should_continue = true;
                cx.update(|cx| {
                    if cx.windows().is_empty() {
                        should_continue = false;
                        return;
                    }

                    let pref = shell_entity.update(cx, |shell, cx| {
                        shell.poll_background_tasks(cx);
                        shell.theme_preference()
                    });

                    if pref == ThemePreference::Auto {
                        let current_omarchy = theme::omarchy_colors_snapshot();
                        let current_rounding = theme::detect_hyprland_rounding();
                        if current_omarchy != last_omarchy || current_rounding != last_rounding {
                            last_omarchy = current_omarchy;
                            last_rounding = current_rounding;
                            let resolved = theme::apply_theme(pref, cx);
                            shell_entity.update(cx, |shell, cx| {
                                shell.set_theme_label(resolved.source_label, cx);
                            });
                            cx.refresh_windows();
                        }
                    }
                });

                if !should_continue {
                    break;
                }
            }
        })
        .detach();

        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_requires_display_server_and_vulkan_icd() {
        assert!(preflight_gui_with(true, false, true).is_ok());
        assert!(preflight_gui_with(false, true, true).is_ok());
        assert!(preflight_gui_with(false, false, true).is_err());
        assert!(preflight_gui_with(true, false, false).is_err());
    }
}
