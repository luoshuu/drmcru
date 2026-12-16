#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FrontendPreference {
    #[default]
    Auto,
    Gui,
    Tui,
}

impl FrontendPreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gui => "gui",
            Self::Tui => "tui",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemePreference {
    Auto,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchOptions {
    pub demo: bool,
    pub frontend: FrontendPreference,
    pub theme: ThemePreference,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            demo: false,
            frontend: FrontendPreference::Auto,
            theme: ThemePreference::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Launch(LaunchOptions),
    Doctor,
    Help,
    Version,
}

pub fn parse_env_args() -> Result<Command, String> {
    parse_args(std::env::args().skip(1))
}

fn parse_args<I, S>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();

    match args.as_slice() {
        [] => return Ok(Command::Launch(LaunchOptions::default())),
        [arg] if matches!(arg.as_str(), "-h" | "--help" | "help") => return Ok(Command::Help),
        [arg] if matches!(arg.as_str(), "-V" | "--version" | "version") => {
            return Ok(Command::Version);
        }
        [arg] if matches!(arg.as_str(), "doctor" | "--doctor") => return Ok(Command::Doctor),
        _ => {}
    }

    let mut options = LaunchOptions::default();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "demo" | "--demo" => {
                options.demo = true;
            }
            "--gui" => {
                if options.frontend == FrontendPreference::Tui {
                    return Err("cannot combine --gui and --tui".to_string());
                }
                options.frontend = FrontendPreference::Gui;
            }
            "--tui" => {
                if options.frontend == FrontendPreference::Gui {
                    return Err("cannot combine --gui and --tui".to_string());
                }
                options.frontend = FrontendPreference::Tui;
            }
            "--theme" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(
                        "missing value for --theme (expected auto, dark, or light)".to_string()
                    );
                };
                options.theme = parse_theme_value(value)?;
                index += 1;
            }
            _ if arg.starts_with("--theme=") => {
                let value = &arg["--theme=".len()..];
                options.theme = parse_theme_value(value)?;
            }
            "doctor" | "--doctor" | "-h" | "--help" | "help" | "-V" | "--version" | "version" => {
                return Err(format!(
                    "command `{arg}` cannot be combined with other arguments"
                ));
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
        index += 1;
    }

    Ok(Command::Launch(options))
}

fn parse_theme_value(value: &str) -> Result<ThemePreference, String> {
    match value {
        "auto" => Ok(ThemePreference::Auto),
        "dark" => Ok(ThemePreference::Dark),
        "light" => Ok(ThemePreference::Light),
        _ => Err(format!(
            "invalid --theme value `{value}` (expected auto, dark, or light)"
        )),
    }
}

pub fn help_text() -> String {
    let mut lines = vec![
        format!("drmcru {}", env!("CARGO_PKG_VERSION")),
        "Linux DRM/KMS custom resolution utility".to_string(),
        String::new(),
        "Usage:".to_string(),
    ];

    #[cfg(all(feature = "gui", feature = "tui"))]
    {
        lines.push(
            "  drmcru [OPTIONS]          Start GUI (auto-falls back to TUI on TTY/SSH)".to_string(),
        );
        lines.push("  drmcru demo [OPTIONS]     Preview with synthetic display data".to_string());
    }
    #[cfg(all(feature = "gui", not(feature = "tui")))]
    {
        lines.push("  drmcru [OPTIONS]          Start desktop GUI".to_string());
        lines.push("  drmcru demo [OPTIONS]     Preview with synthetic display data".to_string());
    }
    #[cfg(all(not(feature = "gui"), feature = "tui"))]
    {
        lines.push("  drmcru [OPTIONS]          Start terminal UI".to_string());
        lines.push("  drmcru demo [OPTIONS]     Preview with synthetic display data".to_string());
    }
    #[cfg(not(any(feature = "gui", feature = "tui")))]
    {
        lines.push("  (Built without `gui` or `tui` frontends; use `drmcru doctor`.)".to_string());
    }

    lines.extend([
        "  drmcru doctor             Print noninteractive diagnostics".to_string(),
        "  drmcru --version          Print version".to_string(),
        "  drmcru --help             Show this help".to_string(),
    ]);

    #[cfg(any(feature = "gui", feature = "tui"))]
    {
        lines.push(String::new());
        lines.push("Options:".to_string());
        #[cfg(feature = "gui")]
        lines.push("  --gui                     Require the desktop GUI".to_string());
        #[cfg(feature = "tui")]
        lines.push("  --tui                     Force the terminal UI".to_string());
        #[cfg(feature = "gui")]
        lines.push(
            "  --theme <auto|dark|light> GUI color theme (default: auto; syncs Omarchy when present)"
                .to_string(),
        );
    }

    #[cfg(all(feature = "gui", feature = "tui"))]
    {
        lines.push(String::new());
        lines.push("Config & Environment:".to_string());
        lines.push("  DRMCRU_FRONTEND=<auto|gui|tui>  Override default frontend".to_string());
        lines.push(
            "  ~/.config/drmcru/config.toml    Persistent config (`frontend = \"tui\"`)"
                .to_string(),
        );
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_args_launches_with_default_options() {
        assert_eq!(
            parse_args(Vec::<String>::new()),
            Ok(Command::Launch(LaunchOptions::default()))
        );
    }

    #[test]
    fn parses_supported_commands_and_flags() {
        assert_eq!(parse_args(["doctor"]), Ok(Command::Doctor));
        assert_eq!(parse_args(["--doctor"]), Ok(Command::Doctor));
        assert_eq!(
            parse_args(["demo"]),
            Ok(Command::Launch(LaunchOptions {
                demo: true,
                frontend: FrontendPreference::Auto,
                theme: ThemePreference::Auto,
            }))
        );
        assert_eq!(
            parse_args(["--demo"]),
            Ok(Command::Launch(LaunchOptions {
                demo: true,
                frontend: FrontendPreference::Auto,
                theme: ThemePreference::Auto,
            }))
        );
        assert_eq!(
            parse_args(["demo", "--tui"]),
            Ok(Command::Launch(LaunchOptions {
                demo: true,
                frontend: FrontendPreference::Tui,
                theme: ThemePreference::Auto,
            }))
        );
        assert_eq!(
            parse_args(["--tui", "demo"]),
            Ok(Command::Launch(LaunchOptions {
                demo: true,
                frontend: FrontendPreference::Tui,
                theme: ThemePreference::Auto,
            }))
        );
        assert_eq!(
            parse_args(["--gui", "--theme", "dark"]),
            Ok(Command::Launch(LaunchOptions {
                demo: false,
                frontend: FrontendPreference::Gui,
                theme: ThemePreference::Dark,
            }))
        );
        assert_eq!(
            parse_args(["--theme=light", "demo"]),
            Ok(Command::Launch(LaunchOptions {
                demo: true,
                frontend: FrontendPreference::Auto,
                theme: ThemePreference::Light,
            }))
        );
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["-h"]), Ok(Command::Help));
        assert_eq!(parse_args(["--version"]), Ok(Command::Version));
        assert_eq!(parse_args(["-V"]), Ok(Command::Version));
    }

    #[test]
    fn rejects_unknown_and_conflicting_arguments() {
        assert!(parse_args(["--bad"]).is_err());
        assert!(parse_args(["doctor", "--extra"]).is_err());
        assert!(parse_args(["doctor", "--tui"]).is_err());
        assert!(parse_args(["--gui", "--tui"]).is_err());
        assert!(parse_args(["--theme"]).is_err());
        assert!(parse_args(["--theme", "neon"]).is_err());
    }
}
