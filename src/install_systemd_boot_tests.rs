use super::*;
use std::os::unix::fs::symlink;

const BASE_ARGS: &str = "root=UUID=test rw quiet";

/// Omarchy's boot store with stand-ins for its tools: omarchy-boot-rebuild
/// builds one image per kernel from the mkinitcpio FILES and records the
/// command line omarchy-boot-sync assembles, as the real one does.
struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "drmcru-sdboot-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for path in [
            "bin",
            "cmdline.d",
            "firmware-root/edid",
            "tmp",
            "locks",
            "modules/test-6.0",
            "drm/card0-DP-1",
            "drm/card0-HDMI-A-1",
            "store/current",
            "store/images/linux-test-0",
        ] {
            fs::create_dir_all(dir.join(path)).unwrap();
        }
        let fixture = Self { dir };
        let dir = &fixture.dir;
        fs::write(dir.join("source.bin"), b"new-edid").unwrap();
        fs::write(dir.join("mkinitcpio.conf"), "FILES=()\n").unwrap();
        fs::write(dir.join("kernel-cmdline"), format!("{BASE_ARGS}\n")).unwrap();
        fs::write(dir.join("modules/test-6.0/pkgbase"), "linux-test").unwrap();
        fs::write(dir.join("drm/card0-DP-1/status"), "connected").unwrap();
        fs::write(dir.join("drm/card0-HDMI-A-1/status"), "connected").unwrap();
        fs::write(
            dir.join("store/images/linux-test-0/manifest"),
            format!("PKGBASE=linux-test\nCMDLINE={BASE_ARGS}\n"),
        )
        .unwrap();
        symlink(
            "../images/linux-test-0",
            dir.join("store/current/linux-test"),
        )
        .unwrap();
        fixture.command("id", "printf '0\\n'");
        fixture.command("pacman", "exit 0");
        fixture.command("mkinitcpio", "exit 0");
        fixture.command("lsinitcpio", "tar -xf \"$2\"");
        fixture.command(
            "omarchy-boot-backend",
            "printf '%s\\n' \"${TEST_BACKEND:-systemd-boot}\"",
        );
        fixture.command(
            "omarchy-boot-sync",
            r#"
shopt -s nullglob
case "$1" in
cmdline)
    {
        cat "$TEST_ROOT/kernel-cmdline"
        for file in "$TEST_ROOT"/cmdline.d/*.conf; do grep -v '^[[:space:]]*#' "$file" || true; done
    } | tr -s '[:space:]' ' ' | sed 's/^ //; s/ $//'
    ;;
verify) [ ! -e "$TEST_ROOT/fail-verify" ] ;;
*) exit 2 ;;
esac
"#,
        );
        fixture.command(
            "omarchy-boot-rebuild",
            r#"
shopt -s nullglob
count=0
[ ! -e "$TEST_ROOT/rebuild-count" ] || count="$(cat "$TEST_ROOT/rebuild-count")"
count=$((count + 1)); printf '%s' "$count" > "$TEST_ROOT/rebuild-count"
[ ! -e "$TEST_ROOT/fail-build" ] || exit 1
if [ -e "$TEST_ROOT/fail-first-build" ] && [ "$count" -eq 1 ]; then exit 1; fi
cmdline="$(omarchy-boot-sync cmdline)"
if [ -e "$TEST_ROOT/wrong-cmdline" ] && [ "$count" -eq 1 ]; then cmdline="root=wrong"; fi
for kernel in "$TEST_ROOT"/modules/*/; do
    pkgbase="$(cat "$kernel/pkgbase")"
    payload="$(mktemp -d "$TEST_ROOT/payload.XXXXXX")"
    FILES=()
    source "$TEST_ROOT/mkinitcpio.conf"
    for config in "$TEST_ROOT/mkinitcpio.conf.d/"*.conf; do source "$config"; done
    for file in "${FILES[@]}"; do
        relative="${file#"$TEST_ROOT/firmware-root/"}"
        dest="$payload/usr/lib/firmware/$relative"
        mkdir -p "${dest%/*}"
        cp -- "$file" "$dest"
        if [ -e "$TEST_ROOT/wrong-firmware" ] && [ "$count" -eq 1 ]; then
            printf stale > "$dest"
        fi
    done
    image="$pkgbase-$count"
    mkdir -p "$TEST_ROOT/store/images/$image"
    tar -cf "$TEST_ROOT/store/images/$image/initramfs.img" -C "$payload" .
    rm -rf -- "$payload"
    printf 'PKGBASE=%s\nCMDLINE=%s\n' "$pkgbase" "$cmdline" > "$TEST_ROOT/store/images/$image/manifest"
    ln -sfn "../images/$image" "$TEST_ROOT/store/current/$pkgbase"
done
"#,
        );
        fixture
    }

    fn command(&self, name: &str, body: &str) {
        let path = self.dir.join("bin").join(name);
        fs::write(&path, format!("#!/bin/bash\nset -euo pipefail\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn run(&self, uninstall: bool, connector: &str) -> std::process::Output {
        self.run_env(uninstall, connector, &[])
    }

    fn run_env(
        &self,
        uninstall: bool,
        connector: &str,
        environment: &[(&str, &str)],
    ) -> std::process::Output {
        let name = format!("drmcru_custom_{connector}.bin");
        let source = self.dir.join("source.bin");
        let hash = sha256_hex(&fs::read(&source).unwrap());
        let mut script = build_override_script(
            BootBackend::OmarchySystemdBoot,
            connector,
            &name,
            (!uninstall).then_some(source.as_path()),
            (!uninstall).then_some(hash.as_str()),
        );
        for (variable, original, relative) in [
            ("LSINITCPIO_BIN", "/usr/bin/lsinitcpio", "bin/lsinitcpio"),
            (
                "BOOT_BACKEND_BIN",
                OMARCHY_BOOT_BACKEND,
                "bin/omarchy-boot-backend",
            ),
            (
                "BOOT_SYNC_BIN",
                "/usr/bin/omarchy-boot-sync",
                "bin/omarchy-boot-sync",
            ),
            (
                "BOOT_REBUILD_BIN",
                "/usr/bin/omarchy-boot-rebuild",
                "bin/omarchy-boot-rebuild",
            ),
            ("BOOT_STORE", OMARCHY_BOOT_STORE, "store"),
            ("FIRMWARE_ROOT", "/lib/firmware", "firmware-root"),
            ("MKINIT", "/etc/mkinitcpio.conf", "mkinitcpio.conf"),
            ("CMDLINE_DIR", "/etc/cmdline.d", "cmdline.d"),
            (
                "PACKAGE_LOCK",
                "/var/lib/pacman/db.lck",
                "locks/package.lock",
            ),
            ("TRANSACTION_ROOT", "/var/tmp", "tmp"),
            ("DRM_ROOT", "/sys/class/drm", "drm"),
        ] {
            let assignment = format!("{variable}=\"{original}\"");
            assert!(script.contains(&assignment), "{assignment}");
            script = script.replace(
                &assignment,
                &format!(
                    "{variable}={}",
                    shell_quote(&self.dir.join(relative).display().to_string())
                ),
            );
        }
        Command::new("bash")
            .args(["-c", &script])
            .env("TEST_ROOT", &self.dir)
            .envs(environment.iter().copied())
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.dir.join("bin").display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .output()
            .unwrap()
    }

    fn dropin(&self) -> PathBuf {
        self.dir.join("cmdline.d/drmcru-edid.conf")
    }

    fn firmware(&self, connector: &str) -> PathBuf {
        self.dir
            .join(format!("firmware-root/edid/drmcru_custom_{connector}.bin"))
    }

    fn mkinitcpio_dropin(&self) -> String {
        fs::read_to_string(self.dir.join("mkinitcpio.conf.d/20-drmcru.conf")).unwrap_or_default()
    }

    fn current_cmdline(&self) -> String {
        fs::read_to_string(self.dir.join("store/current/linux-test/manifest"))
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("CMDLINE=").map(str::to_string))
            .unwrap()
    }

    fn status(&self, connector: &str) -> InstalledOverrideStatus {
        let parameter = format!("drm.edid_firmware={connector}:edid/drmcru_custom_{connector}.bin");
        inspect_systemd_boot_override_with_paths(
            connector,
            &format!("drmcru_custom_{connector}.bin"),
            &parameter,
            SystemdBootInspectionPaths {
                firmware_target: &self.firmware(connector),
                mkinitcpio_conf: &self.dir.join("mkinitcpio.conf"),
                mkinitcpio_dropin: &self.dir.join("mkinitcpio.conf.d/20-drmcru.conf"),
                cmdline_dropin: &self.dropin(),
                boot_store: &self.dir.join("store"),
                active_cmdline: &self.dir.join("proc-cmdline"),
            },
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn success(output: &std::process::Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn failure(output: &std::process::Output, message: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "unexpected success:\n{stderr}");
    assert!(
        stderr.contains(message),
        "expected {message:?} in:\n{stderr}"
    );
}

const DP1: &str = "DP-1:edid/drmcru_custom_DP-1.bin";
const HDMI: &str = "HDMI-A-1:edid/drmcru_custom_HDMI-A-1.bin";

#[test]
fn install_writes_the_cmdline_dropin_and_verifies_rebuilt_images() {
    let fixture = Fixture::new();
    success(&fixture.run(false, "DP-1"));

    let dropin = fs::read_to_string(fixture.dropin()).unwrap();
    assert!(dropin.starts_with("# EDID overrides managed by drmcru"));
    assert!(dropin.contains(&format!("drm.edid_firmware={DP1}")));
    assert_eq!(fs::read(fixture.firmware("DP-1")).unwrap(), b"new-edid");
    assert!(
        fixture
            .mkinitcpio_dropin()
            .contains(&fixture.firmware("DP-1").display().to_string())
    );
    assert_eq!(
        fixture.current_cmdline(),
        format!("{BASE_ARGS} drm.edid_firmware={DP1}")
    );
    assert!(!fixture.dir.join("locks/package.lock").exists());

    let status = fixture.status("DP-1");
    assert!(status.cmdline_dropin_references_kernel_parameter);
    assert_eq!(status.bootloader_cmdline_entries, 1);
    assert_eq!(status.bootloader_cmdline_entries_with_kernel_parameter, 1);
    assert_eq!(status.short_label(), "installed, reboot pending");
    fs::write(fixture.dir.join("proc-cmdline"), fixture.current_cmdline()).unwrap();
    assert_eq!(fixture.status("DP-1").short_label(), "active");
}

#[test]
fn monitors_share_one_parameter_and_uninstall_keeps_the_others() {
    let fixture = Fixture::new();
    success(&fixture.run(false, "DP-1"));
    success(&fixture.run(false, "HDMI-A-1"));
    assert_eq!(
        fixture.current_cmdline(),
        format!("{BASE_ARGS} drm.edid_firmware={DP1},{HDMI}")
    );

    success(&fixture.run(true, "DP-1"));
    assert_eq!(
        fixture.current_cmdline(),
        format!("{BASE_ARGS} drm.edid_firmware={HDMI}")
    );
    assert!(!fixture.firmware("DP-1").exists());
    assert!(fixture.firmware("HDMI-A-1").exists());
    let mkinitcpio = fixture.mkinitcpio_dropin();
    assert!(!mkinitcpio.contains("drmcru_custom_DP-1.bin"));
    assert!(mkinitcpio.contains("drmcru_custom_HDMI-A-1.bin"));
    assert_eq!(fixture.status("DP-1").short_label(), "not installed");

    success(&fixture.run(true, "HDMI-A-1"));
    assert!(!fixture.dropin().exists());
    assert_eq!(fixture.current_cmdline(), BASE_ARGS);
    assert!(fixture.mkinitcpio_dropin().is_empty());
}

#[test]
fn a_dropin_carried_over_from_limine_is_taken_over() {
    // omarchy-boot-switch copies the Limine drop-in's parameters without a header.
    let fixture = Fixture::new();
    fs::write(fixture.dropin(), format!("drm.edid_firmware={HDMI}\n")).unwrap();
    fs::write(fixture.firmware("HDMI-A-1"), b"old-edid").unwrap();
    success(&fixture.run(false, "DP-1"));
    assert_eq!(
        fixture.current_cmdline(),
        format!("{BASE_ARGS} drm.edid_firmware={HDMI},{DP1}")
    );
    // The carried-over firmware now reaches the initramfs too.
    assert!(
        fixture
            .mkinitcpio_dropin()
            .contains("drmcru_custom_HDMI-A-1.bin")
    );
}

#[test]
fn reinstalling_a_monitor_replaces_its_firmware() {
    let fixture = Fixture::new();
    success(&fixture.run(false, "DP-1"));
    fs::write(fixture.dir.join("source.bin"), b"newer-edid").unwrap();
    success(&fixture.run(false, "DP-1"));
    assert_eq!(fs::read(fixture.firmware("DP-1")).unwrap(), b"newer-edid");
    assert_eq!(
        fs::read_to_string(fixture.dropin())
            .unwrap()
            .matches("drm.edid_firmware=")
            .count(),
        1
    );
}

#[test]
fn a_failed_rebuild_restores_files_and_rebuilds_the_previous_images() {
    for flag in ["fail-first-build", "wrong-firmware", "wrong-cmdline"] {
        let fixture = Fixture::new();
        fs::write(fixture.dir.join(flag), "").unwrap();
        let output = fixture.run(false, "DP-1");
        failure(&output, "Restored configuration, firmware and boot images");
        assert!(!fixture.dropin().exists(), "{flag}");
        assert!(!fixture.firmware("DP-1").exists(), "{flag}");
        assert!(fixture.mkinitcpio_dropin().is_empty(), "{flag}");
        assert_eq!(fixture.current_cmdline(), BASE_ARGS, "{flag}");
        assert!(!fixture.dir.join("locks/package.lock").exists());
    }
}

#[test]
fn a_failed_verify_after_rebuild_rolls_back() {
    let fixture = Fixture::new();
    success(&fixture.run(false, "DP-1"));
    fs::write(fixture.dir.join("fail-verify"), "").unwrap();
    let output = fixture.run(true, "DP-1");
    failure(&output, "Recovery was incomplete");
    // Files are back even though the rebuilt images could not be verified.
    assert!(fixture.dropin().exists());
    assert!(fixture.firmware("DP-1").exists());
}

#[test]
fn an_unrecoverable_rollback_warns_against_rebooting() {
    let fixture = Fixture::new();
    fs::write(fixture.dir.join("fail-build"), "").unwrap();
    let output = fixture.run(false, "DP-1");
    failure(&output, "Do not reboot");
    assert!(!fixture.dropin().exists());
}

#[test]
fn other_edid_parameters_and_foreign_settings_are_refused_before_changes() {
    let fixture = Fixture::new();
    fs::write(
        fixture.dir.join("kernel-cmdline"),
        format!("{BASE_ARGS} drm.edid_firmware={HDMI}\n"),
    )
    .unwrap();
    failure(
        &fixture.run(false, "DP-1"),
        "Another kernel command-line source sets drm.edid_firmware",
    );
    assert!(!fixture.dropin().exists());
    assert!(!fixture.firmware("DP-1").exists());

    let fixture = Fixture::new();
    fs::write(fixture.dropin(), "quiet\n").unwrap();
    failure(&fixture.run(false, "DP-1"), "holds settings other than");
    assert_eq!(fs::read_to_string(fixture.dropin()).unwrap(), "quiet\n");
    assert!(!fixture.dir.join("rebuild-count").exists());
}

#[test]
fn a_machine_omarchy_starts_with_limine_is_refused() {
    let fixture = Fixture::new();
    let output = fixture.run_env(false, "DP-1", &[("TEST_BACKEND", "limine")]);
    failure(&output, "does not start this machine with systemd-boot");
    assert!(!fixture.firmware("DP-1").exists());
}

#[test]
fn missing_connectors_cannot_be_installed_but_can_be_removed() {
    let fixture = Fixture::new();
    failure(&fixture.run(false, "DP-3"), "no longer available");
    success(&fixture.run(false, "DP-1"));
    fs::remove_dir_all(fixture.dir.join("drm/card0-DP-1")).unwrap();
    success(&fixture.run(true, "DP-1"));
    assert!(!fixture.dropin().exists());
}

#[test]
fn generated_scripts_parse() {
    for uninstall in [false, true] {
        let script = build_override_script(
            BootBackend::OmarchySystemdBoot,
            "DP-1",
            "drmcru_custom_DP-1.bin",
            (!uninstall).then_some(Path::new("/tmp/source.bin")),
            None,
        );
        let output = Command::new("bash")
            .args(["-n", "-c", &script])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn omarchy_backend_output_is_classified() {
    assert_eq!(
        parse_boot_backend("systemd-boot\n"),
        BootBackend::OmarchySystemdBoot
    );
    assert_eq!(parse_boot_backend("limine\n"), BootBackend::Limine);
    assert_eq!(parse_boot_backend("none\n"), BootBackend::Limine);
}

#[test]
fn systemd_boot_support_needs_omarchy_tools_but_not_limine() {
    let report = SystemSupportReport {
        backend: BootBackend::OmarchySystemdBoot,
        pkexec_available: true,
        mkinitcpio_available: true,
        mkinitcpio_conf_present: true,
        mkinitcpio_presets_present: false,
        limine_mkinitcpio_available: false,
        limine_conf_present: false,
        limine_has_cmdline: false,
        limine_validation_deferred: false,
        omarchy_boot_tools_available: true,
        read_warnings: Vec::new(),
    };
    assert!(report.is_supported(), "{:?}", report.blocking_issues());
    assert!(
        report
            .summary_lines()
            .iter()
            .all(|line| !line.contains("limine"))
    );

    let missing = SystemSupportReport {
        omarchy_boot_tools_available: false,
        ..report
    };
    assert!(!missing.is_supported());
}

#[test]
fn systemd_boot_previews_name_the_cmdline_dropin() {
    let plan = InstallPlan {
        connector: "DP-1".into(),
        edid_source: "/tmp/source.bin".into(),
        edid_file_name: "drmcru_custom_DP-1.bin".into(),
        kernel_parameter: format!("drm.edid_firmware={DP1}"),
    };
    let lines = InstallPreview::from_plan(&plan, BootBackend::OmarchySystemdBoot).summary_lines();
    assert!(lines.iter().any(|line| line.contains(CMDLINE_DROPIN)));
    assert!(lines.iter().all(|line| !line.contains("limine")));
    let uninstall = UninstallPlan {
        connector: plan.connector,
        edid_file_name: plan.edid_file_name,
        kernel_parameter: plan.kernel_parameter,
    };
    let lines =
        UninstallPreview::from_plan(&uninstall, BootBackend::OmarchySystemdBoot).summary_lines();
    assert!(lines.iter().any(|line| line.contains(CMDLINE_DROPIN)));
}

#[test]
fn root_level_firmware_path_without_subdirectory_snapshots_cleanly() {
    let fixture = Fixture::new();
    fs::write(fixture.dir.join("firmware-root/custom.bin"), b"root-edid").unwrap();
    fs::write(fixture.dropin(), "drm.edid_firmware=HDMI-A-1:custom.bin\n").unwrap();

    success(&fixture.run(false, "DP-1"));
    assert!(fixture.current_cmdline().contains("HDMI-A-1:custom.bin"));
    assert!(
        fixture
            .current_cmdline()
            .contains("DP-1:edid/drmcru_custom_DP-1.bin")
    );
}
