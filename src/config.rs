use crate::cli::FrontendPreference;
use std::env;
use std::ffi::OsStr;
use std::fs;
#[cfg(any(all(feature = "gui", feature = "tui"), test))]
use std::io::Write;
use std::path::{Path, PathBuf};
#[cfg(any(all(feature = "gui", feature = "tui"), test))]
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_CONFIG_BYTES: u64 = 64 * 1024;
#[cfg(any(all(feature = "gui", feature = "tui"), test))]
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UserConfig {
    pub frontend: FrontendPreference,
}

pub fn config_path() -> Option<PathBuf> {
    config_path_for_env(
        env::var_os("XDG_CONFIG_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    )
}

fn config_path_for_env(xdg_config_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home.filter(|value| !value.is_empty()) {
        let path = Path::new(xdg);
        if path.is_absolute() {
            return Some(path.join("drmcru").join("config.toml"));
        }
    }
    home.filter(|value| !value.is_empty()).map(|home_dir| {
        PathBuf::from(home_dir)
            .join(".config")
            .join("drmcru")
            .join("config.toml")
    })
}

pub fn parse_frontend_value(raw: &str) -> Result<FrontendPreference, String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("auto") {
        Ok(FrontendPreference::Auto)
    } else if trimmed.eq_ignore_ascii_case("gui") {
        Ok(FrontendPreference::Gui)
    } else if trimmed.eq_ignore_ascii_case("tui") {
        Ok(FrontendPreference::Tui)
    } else {
        Err(format!(
            "invalid frontend value `{trimmed}` (expected auto, gui, or tui)"
        ))
    }
}

pub fn parse_user_config(raw: &str) -> Result<UserConfig, String> {
    let mut config = UserConfig::default();
    for (line_idx, line) in raw.lines().enumerate() {
        let stripped = strip_toml_comment(line).trim();
        if stripped.is_empty() {
            continue;
        }
        let Some((key, value)) = stripped.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", line_idx + 1));
        };
        let key = key.trim();
        let value = unquote_toml_value(value.trim());
        if key == "frontend" {
            config.frontend = parse_frontend_value(value)
                .map_err(|err| format!("line {}: {err}", line_idx + 1))?;
        }
    }
    Ok(config)
}

fn strip_toml_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if let Some(q) = quote {
            if q == '"' && escaped {
                escaped = false;
                continue;
            }
            if q == '"' && ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == q {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn unquote_toml_value(value: &str) -> &str {
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

pub fn load_user_config_from(path: &Path) -> Result<Option<UserConfig>, String> {
    let metadata = match fs::metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("cannot stat {}: {err}", path.display())),
    };
    if !metadata.is_file() {
        return Err(format!("{} is not a regular file", path.display()));
    }
    if metadata.len() > MAX_CONFIG_BYTES {
        return Err(format!(
            "{} exceeds {MAX_CONFIG_BYTES} bytes",
            path.display()
        ));
    }
    let raw =
        fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    parse_user_config(&raw).map(Some)
}

pub fn load_user_config() -> UserConfig {
    let Some(path) = config_path() else {
        return UserConfig::default();
    };
    match load_user_config_from(&path) {
        Ok(Some(cfg)) => cfg,
        Ok(None) => UserConfig::default(),
        Err(err) => {
            eprintln!("Warning: ignoring {}: {err}", path.display());
            UserConfig::default()
        }
    }
}

pub fn resolve_frontend(
    cli_pref: FrontendPreference,
    env_value: Option<&str>,
    config_pref: FrontendPreference,
) -> Result<FrontendPreference, String> {
    if cli_pref != FrontendPreference::Auto {
        return Ok(cli_pref);
    }
    if let Some(raw) = env_value.map(str::trim).filter(|value| !value.is_empty()) {
        return parse_frontend_value(raw)
            .map_err(|err| format!("invalid DRMCRU_FRONTEND value: {err}"));
    }
    Ok(config_pref)
}

#[cfg(any(feature = "gui", feature = "tui", test))]
pub fn resolve_effective_frontend(
    cli_pref: FrontendPreference,
) -> Result<FrontendPreference, String> {
    let env_value = env::var("DRMCRU_FRONTEND")
        .ok()
        .filter(|value| !value.trim().is_empty());
    let config_pref = load_user_config().frontend;
    resolve_frontend(cli_pref, env_value.as_deref(), config_pref)
}

pub fn describe_frontend_preference() -> String {
    if let Ok(raw) = env::var("DRMCRU_FRONTEND")
        && !raw.trim().is_empty()
    {
        return match parse_frontend_value(&raw) {
            Ok(pref) => format!("{} (DRMCRU_FRONTEND)", pref.as_str()),
            Err(err) => format!("invalid DRMCRU_FRONTEND ({err})"),
        };
    }
    if let Some(path) = config_path() {
        return match load_user_config_from(&path) {
            Ok(Some(cfg)) => format!("{} ({})", cfg.frontend.as_str(), path.display()),
            Ok(None) => "auto (default)".to_string(),
            Err(err) => format!("auto (ignoring {}: {err})", path.display()),
        };
    }
    "auto (default)".to_string()
}

#[cfg(all(feature = "gui", feature = "tui"))]
pub fn save_frontend_preference(pref: FrontendPreference) -> Result<PathBuf, String> {
    let path = config_path().ok_or_else(|| {
        "cannot determine config directory (XDG_CONFIG_HOME and HOME are unset)".to_string()
    })?;
    save_frontend_preference_to(&path, pref)?;
    Ok(path)
}

#[cfg(any(all(feature = "gui", feature = "tui"), test))]
pub fn save_frontend_preference_to(path: &Path, pref: FrontendPreference) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid config path {}", path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;

    let existing = match fs::metadata(path) {
        Ok(meta) => {
            if !meta.is_file() {
                return Err(format!("{} is not a regular file", path.display()));
            }
            if meta.len() > MAX_CONFIG_BYTES {
                return Err(format!(
                    "{} exceeds {MAX_CONFIG_BYTES} bytes",
                    path.display()
                ));
            }
            Some(
                fs::read_to_string(path)
                    .map_err(|err| format!("cannot read {}: {err}", path.display()))?,
            )
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(format!("cannot stat {}: {err}", path.display())),
    };

    let updated = render_updated_config(existing.as_deref(), pref);
    write_atomic(path, parent, updated.as_bytes())
}

#[cfg(any(all(feature = "gui", feature = "tui"), test))]
fn render_updated_config(existing: Option<&str>, pref: FrontendPreference) -> String {
    let assignment = format!("frontend = \"{}\"", pref.as_str());
    let Some(existing) = existing else {
        return format!("# Default frontend: \"auto\", \"gui\", or \"tui\"\n{assignment}\n");
    };

    let mut out = Vec::new();
    let mut replaced = false;
    for line in existing.lines() {
        let stripped = strip_toml_comment(line).trim();
        if !replaced
            && let Some((key, _)) = stripped.split_once('=')
            && key.trim() == "frontend"
        {
            out.push(assignment.clone());
            replaced = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !replaced {
        out.push(assignment);
    }
    let mut rendered = out.join("\n");
    rendered.push('\n');
    rendered
}

#[cfg(any(all(feature = "gui", feature = "tui"), test))]
fn write_atomic(target: &Path, parent: &Path, bytes: &[u8]) -> Result<(), String> {
    let pid = std::process::id();
    for _ in 0..32 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(".config.toml.tmp.{pid}.{seq}"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(mut file) => {
                let write_res = file.write_all(bytes).and_then(|()| file.sync_all());
                drop(file);
                if let Err(err) = write_res {
                    let _ = fs::remove_file(&temp_path);
                    return Err(format!("cannot write {}: {err}", temp_path.display()));
                }
                if let Err(err) = fs::rename(&temp_path, target) {
                    let _ = fs::remove_file(&temp_path);
                    return Err(format!("cannot replace {}: {err}", target.display()));
                }
                return Ok(());
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("cannot create {}: {err}", temp_path.display())),
        }
    }
    Err(format!(
        "could not allocate temporary file in {}",
        parent.display()
    ))
}

#[cfg(all(feature = "gui", feature = "tui"))]
pub fn toggle_default_frontend(
    current: FrontendPreference,
) -> Result<(FrontendPreference, PathBuf), String> {
    let next = match current {
        FrontendPreference::Tui => FrontendPreference::Auto,
        FrontendPreference::Auto | FrontendPreference::Gui => FrontendPreference::Tui,
    };
    let path = save_frontend_preference(next)?;
    Ok((next, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_path_prefers_absolute_xdg_config_home_then_home() {
        assert_eq!(
            config_path_for_env(Some(OsStr::new("/tmp/xdg")), Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/tmp/xdg/drmcru/config.toml"))
        );
        assert_eq!(
            config_path_for_env(
                Some(OsStr::new("relative/xdg")),
                Some(OsStr::new("/home/u"))
            ),
            Some(PathBuf::from("/home/u/.config/drmcru/config.toml"))
        );
        assert_eq!(
            config_path_for_env(None, Some(OsStr::new("/home/u"))),
            Some(PathBuf::from("/home/u/.config/drmcru/config.toml"))
        );
        assert_eq!(config_path_for_env(None, None), None);
    }

    #[test]
    fn save_and_load_frontend_round_trips_and_preserves_other_keys() {
        let dir = env::temp_dir().join(format!("drmcru-config-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("drmcru").join("config.toml");

        save_frontend_preference_to(&path, FrontendPreference::Tui).unwrap();
        assert_eq!(
            load_user_config_from(&path).unwrap(),
            Some(UserConfig {
                frontend: FrontendPreference::Tui,
            })
        );

        fs::write(
            &path,
            "# header comment\nother_key = \"keep\"\nfrontend = \"tui\"\n",
        )
        .unwrap();
        save_frontend_preference_to(&path, FrontendPreference::Auto).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("# header comment"));
        assert!(raw.contains("other_key = \"keep\""));
        assert!(raw.contains("frontend = \"auto\""));
        assert_eq!(
            load_user_config_from(&path).unwrap(),
            Some(UserConfig {
                frontend: FrontendPreference::Auto,
            })
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_frontend_uses_cli_then_env_then_config() {
        assert_eq!(
            resolve_frontend(
                FrontendPreference::Gui,
                Some("tui"),
                FrontendPreference::Tui
            ),
            Ok(FrontendPreference::Gui)
        );
        assert_eq!(
            resolve_frontend(
                FrontendPreference::Auto,
                Some("tui"),
                FrontendPreference::Gui
            ),
            Ok(FrontendPreference::Tui)
        );
        assert_eq!(
            resolve_frontend(FrontendPreference::Auto, None, FrontendPreference::Tui),
            Ok(FrontendPreference::Tui)
        );
        assert_eq!(
            resolve_frontend(
                FrontendPreference::Auto,
                Some("  "),
                FrontendPreference::Gui
            ),
            Ok(FrontendPreference::Gui)
        );
    }

    #[test]
    fn resolve_frontend_rejects_invalid_env_value() {
        let err = resolve_frontend(
            FrontendPreference::Auto,
            Some("wayland"),
            FrontendPreference::Auto,
        )
        .unwrap_err();
        assert!(err.contains("DRMCRU_FRONTEND"));
    }

    #[test]
    fn parse_user_config_handles_comments_quotes_and_rejects_bad_values() {
        let parsed = parse_user_config(
            "# comment\n\nfrontend = 'TUI' # inline comment\nunknown = \"ignored # hash\"\n",
        )
        .unwrap();
        assert_eq!(parsed.frontend, FrontendPreference::Tui);
        assert!(parse_user_config("frontend = \"bogus\"").is_err());
        assert!(parse_user_config("not_an_assignment").is_err());
    }
}
