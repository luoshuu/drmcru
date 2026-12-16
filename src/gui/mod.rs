mod chrome;
mod editors;
mod modals;
mod shell;
mod tables;
pub(crate) mod theme;
pub(crate) mod timing_visuals;

use crate::cli::{LaunchOptions, ThemePreference};
use crate::models::Monitor;
use anyhow::{Result, bail};
use gpui_kit::{AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use std::cell::RefCell;
use std::env;
use std::path::{Path, PathBuf};
use std::rc::Rc;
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
    for var in ["VK_DRIVER_FILES", "VK_ADD_DRIVER_FILES", "VK_ICD_FILENAMES"] {
        if let Some(value) = env::var_os(var)
            && !value.is_empty()
        {
            return true;
        }
    }

    let mut dirs = vec![
        PathBuf::from("/usr/share/vulkan/icd.d"),
        PathBuf::from("/etc/vulkan/icd.d"),
        PathBuf::from("/usr/local/share/vulkan/icd.d"),
        PathBuf::from("/run/opengl-driver/share/vulkan/icd.d"),
    ];

    if let Some(xdg_data_home) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(xdg_data_home).join("vulkan/icd.d"));
    }
    for var in ["XDG_DATA_DIRS", "XDG_CONFIG_DIRS"] {
        if let Some(paths) = env::var_os(var) {
            for base in env::split_paths(&paths) {
                dirs.push(base.join("vulkan/icd.d"));
            }
        }
    }

    dirs.iter().any(|dir| directory_has_json(dir))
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

    let open_error: Rc<RefCell<Option<anyhow::Error>>> = Rc::new(RefCell::new(None));
    let open_error_handle = Rc::clone(&open_error);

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

        let (_, shell_entity) = match gpui_kit::open_window(window_options, cx, |window, cx| {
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
        }) {
            Ok(window_and_shell) => window_and_shell,
            Err(err) => {
                *open_error_handle.borrow_mut() = Some(err);
                cx.quit();
                return;
            }
        };

        // Poll async pkexec install completion on a 250ms cadence and watch
        // Omarchy/Hyprland theme changes off the main UI thread.
        let mut last_omarchy = theme::omarchy_colors_snapshot();
        let mut last_rounding = theme::detect_hyprland_rounding();
        cx.spawn(async move |cx| {
            let mut tick: u64 = 0;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                tick = tick.wrapping_add(1);

                let mut should_continue = true;
                let mut pref = ThemePreference::Auto;
                cx.update(|cx| {
                    if cx.windows().is_empty() {
                        should_continue = false;
                        return;
                    }

                    pref = shell_entity.update(cx, |shell, cx| {
                        shell.poll_background_tasks(cx);
                        shell.theme_preference()
                    });
                });

                if !should_continue {
                    break;
                }

                if pref == ThemePreference::Auto && tick.is_multiple_of(4) {
                    let check_rounding = tick.is_multiple_of(12);
                    let last_rounding_copy = last_rounding;
                    let (current_omarchy, current_rounding) = cx
                        .background_executor()
                        .spawn(async move {
                            let omarchy = theme::omarchy_colors_snapshot();
                            let rounding = if check_rounding {
                                theme::detect_hyprland_rounding()
                            } else {
                                last_rounding_copy
                            };
                            (omarchy, rounding)
                        })
                        .await;

                    if current_omarchy != last_omarchy || current_rounding != last_rounding {
                        let rounding = if current_omarchy != last_omarchy && !check_rounding {
                            cx.background_executor()
                                .spawn(async move { theme::detect_hyprland_rounding() })
                                .await
                        } else {
                            current_rounding
                        };
                        last_omarchy = current_omarchy;
                        last_rounding = rounding;
                        let parsed = last_omarchy
                            .as_deref()
                            .and_then(theme::parse_omarchy_colors);
                        cx.update(|cx| {
                            if cx.windows().is_empty() {
                                should_continue = false;
                                return;
                            }
                            let resolved = theme::apply_resolved_theme(
                                pref,
                                parsed.as_ref(),
                                last_rounding,
                                cx,
                            );
                            shell_entity.update(cx, |shell, cx| {
                                shell.set_theme_label(resolved.source_label, cx);
                            });
                            cx.refresh_windows();
                        });
                        if !should_continue {
                            break;
                        }
                    }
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

    if let Some(err) = open_error.borrow_mut().take() {
        return Err(err);
    }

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
