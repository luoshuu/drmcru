#![cfg_attr(not(any(feature = "gui", feature = "tui")), allow(dead_code))]

#[cfg(any(feature = "gui", feature = "tui"))]
mod app;
mod cli;
mod config;
#[cfg(any(feature = "gui", feature = "tui", test))]
mod demo;
mod discovery;
mod doctor;
mod edid;
mod export;
#[cfg(feature = "gui")]
mod gui;
mod hyprland;
mod hyprland_config;
mod install;
mod models;
mod timings;
#[cfg(feature = "tui")]
mod tui;
mod validation;
mod workspace;

use anyhow::Result;
#[cfg(any(feature = "gui", feature = "tui"))]
use cli::FrontendPreference;
use cli::{Command, LaunchOptions};

fn main() -> Result<()> {
    match cli::parse_env_args() {
        Ok(Command::Launch(options)) => run_interactive(options),
        Ok(Command::Doctor) => doctor::run(),
        Ok(Command::Help) => {
            println!("{}", cli::help_text());
            Ok(())
        }
        Ok(Command::Version) => {
            println!("drmcru {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Err(error) => {
            eprintln!("{error}\n\n{}", cli::help_text());
            std::process::exit(2);
        }
    }
}

fn run_interactive(mut options: LaunchOptions) -> Result<()> {
    #[cfg(not(any(feature = "gui", feature = "tui")))]
    {
        let _ = &mut options;
        anyhow::bail!(
            "this drmcru binary was built without `gui` or `tui` features; run `drmcru doctor` instead"
        );
    }

    #[cfg(any(feature = "gui", feature = "tui"))]
    {
        options.frontend =
            config::resolve_effective_frontend(options.frontend).map_err(anyhow::Error::msg)?;
        preflight_frontend(&options)?;

        let monitors = if options.demo {
            demo::monitors()?
        } else {
            discovery::discover_monitors()?
        };

        match options.frontend {
            FrontendPreference::Tui => run_tui(monitors),
            FrontendPreference::Gui => run_gui(monitors, options),
            FrontendPreference::Auto => run_auto(monitors, options),
        }
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
fn preflight_frontend(options: &LaunchOptions) -> Result<()> {
    match options.frontend {
        FrontendPreference::Tui => {
            #[cfg(not(feature = "tui"))]
            anyhow::bail!(
                "this drmcru binary was built without the `tui` feature; run `drmcru --gui` or install a TUI-enabled build"
            );
            #[cfg(feature = "tui")]
            Ok(())
        }
        FrontendPreference::Gui => {
            #[cfg(not(feature = "gui"))]
            anyhow::bail!(
                "this drmcru binary was built without the `gui` feature; run `drmcru --tui` or install a GUI-enabled build"
            );
            #[cfg(feature = "gui")]
            gui::preflight_gui()
        }
        FrontendPreference::Auto => {
            #[cfg(all(feature = "gui", not(feature = "tui")))]
            {
                gui::preflight_gui()
            }
            #[cfg(not(all(feature = "gui", not(feature = "tui"))))]
            Ok(())
        }
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
fn run_auto(monitors: Vec<models::Monitor>, options: LaunchOptions) -> Result<()> {
    #[cfg(feature = "gui")]
    {
        match gui::preflight_gui() {
            Ok(()) => {
                #[cfg(feature = "tui")]
                {
                    match gui::run(monitors.clone(), options) {
                        Ok(()) => Ok(()),
                        Err(reason) => {
                            eprintln!(
                                "Notice: GUI failed to open ({reason}); falling back to TUI."
                            );
                            tui::App::new(monitors).run()
                        }
                    }
                }
                #[cfg(not(feature = "tui"))]
                {
                    gui::run(monitors, options)
                }
            }
            Err(reason) => {
                #[cfg(feature = "tui")]
                {
                    eprintln!("Notice: {reason}; falling back to TUI.");
                    tui::App::new(monitors).run()
                }
                #[cfg(not(feature = "tui"))]
                {
                    let _ = (monitors, options);
                    anyhow::bail!(
                        "GUI unavailable ({reason}), and this binary was built without the `tui` feature"
                    );
                }
            }
        }
    }

    #[cfg(all(not(feature = "gui"), feature = "tui"))]
    {
        let _ = options;
        tui::App::new(monitors).run()
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
fn run_gui(monitors: Vec<models::Monitor>, options: LaunchOptions) -> Result<()> {
    #[cfg(feature = "gui")]
    {
        gui::run(monitors, options)
    }

    #[cfg(not(feature = "gui"))]
    {
        let _ = (monitors, options);
        anyhow::bail!(
            "this drmcru binary was built without the `gui` feature; run `drmcru --tui` or install a GUI-enabled build"
        );
    }
}

#[cfg(any(feature = "gui", feature = "tui"))]
fn run_tui(monitors: Vec<models::Monitor>) -> Result<()> {
    #[cfg(feature = "tui")]
    {
        tui::App::new(monitors).run()
    }

    #[cfg(not(feature = "tui"))]
    {
        let _ = monitors;
        anyhow::bail!(
            "this drmcru binary was built without the `tui` feature; run `drmcru --gui` or install a TUI-enabled build"
        );
    }
}
