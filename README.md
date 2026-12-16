# drmcru

`drmcru` edits Linux monitor EDID data, exports patched EDID binaries, and installs boot-time EDID overrides so the kernel exposes custom resolutions and refresh rates. It ships a native GPUI desktop GUI and a Ratatui terminal UI sharing one EDID engine, with Hyprland integration for live mode discovery, switching, verification, and generated monitor rules.

Running `drmcru` opens the GPUI desktop GUI when a Wayland or X11 display server and a Vulkan driver are present, and falls back to the TUI on headless TTYs or over SSH (`--gui` or `--tui` forces a frontend). To make TUI (or GUI) the persistent default, click **Default: GUI/TUI** in the GUI header, press `g` in the TUI, set `DRMCRU_FRONTEND=tui|gui|auto`, or set `frontend = "tui"` in `~/.config/drmcru/config.toml`. On Omarchy, the GUI follows the active Omarchy theme and Hyprland corner rounding live (`--theme auto|dark|light` overrides it).

> `drmcru` is an early preview. EDID overrides alter display initialization; keep a working mode or recovery boot option available.

### Desktop GUI

[![drmcru GUI](assets/drmcru-gui.png)](assets/drmcru-gui.png)

### Terminal UI

[![drmcru TUI](assets/drmcru.png)](assets/drmcru.png)

## Supported Stacks

This release has been tested on:

- Hyprland 0.56–0.57 with NVIDIA DRM
- External DisplayPort and internal eDP connectors
- Limine with `limine-mkinitcpio`
- Omarchy `systemd-boot` (`omarchy-boot-rebuild`)

Both interfaces and manual Export work on any Linux system exposing `/sys/class/drm`. Hyprland is optional; `hyprctl` enables live mode discovery, switching, and verification. Automatic Install/Update/Uninstall requires `pkexec`, `mkinitcpio`, and either Limine (`limine-entry-tool`, `limine-mkinitcpio`, `objcopy`) or Omarchy's `systemd-boot` tooling (`drmcru` queries `omarchy-boot-backend`). Other setups can use Export.

## Install

### Arch Linux (AUR)

Install [`drmcru-bin`](https://aur.archlinux.org/packages/drmcru-bin) for both the GUI and TUI, plus the `.desktop` entry and icon:

```sh
yay -S drmcru-bin
```

### Prebuilt Release Binaries

Download the x86-64 glibc binary (GUI + TUI, Ubuntu 22.04 / glibc 2.35+) from the [latest release](https://github.com/luoshuu/drmcru/releases/tag/v0.2.0):

```sh
curl -LO https://github.com/luoshuu/drmcru/releases/download/v0.2.0/drmcru-0.2.0-x86_64-unknown-linux-gnu
curl -LO https://github.com/luoshuu/drmcru/releases/download/v0.2.0/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
chmod +x drmcru-0.2.0-x86_64-unknown-linux-gnu
./drmcru-0.2.0-x86_64-unknown-linux-gnu doctor
./drmcru-0.2.0-x86_64-unknown-linux-gnu
```

For headless or minimal systems without Wayland or Vulkan libraries, download the static musl TUI-only binary:

```sh
curl -LO https://github.com/luoshuu/drmcru/releases/download/v0.2.0/drmcru-0.2.0-tui-x86_64-unknown-linux-musl
curl -LO https://github.com/luoshuu/drmcru/releases/download/v0.2.0/SHA256SUMS
sha256sum -c --ignore-missing SHA256SUMS
chmod +x drmcru-0.2.0-tui-x86_64-unknown-linux-musl
./drmcru-0.2.0-tui-x86_64-unknown-linux-musl
```

Run `drmcru` as your normal desktop user rather than `sudo`. It elevates only the Install/Update/Uninstall transaction via `pkexec`; running the full app as root hides your Wayland/Hyprland session and writes root-owned exports.

## Build From Source

Building requires Rust 1.95 or newer. The GUI + TUI build also requires development headers for `libxkbcommon`, `libxkbcommon-x11`, `libxcb`, `wayland`, and `fontconfig`, plus a Vulkan ICD at runtime.

```sh
git clone https://github.com/luoshuu/drmcru.git
cd drmcru
cargo build --release
./target/release/drmcru doctor
./target/release/drmcru
```

To build only the TUI without GPUI dependencies:

```sh
cargo build --release --no-default-features --features tui
```

Common invocations:

```sh
cargo run                            # Auto-select GUI, fall back to TUI on TTY/SSH
cargo run -- --tui                   # Force the Ratatui TUI
cargo run -- --gui                   # Require the GPUI desktop GUI
DRMCRU_FRONTEND=tui cargo run        # Override default frontend via env (or ~/.config/drmcru/config.toml)
cargo run -- --theme dark            # Override theme: auto, dark, or light
cargo run -- demo                    # Preview with synthetic displays
cargo run -- demo --tui              # Preview TUI with synthetic displays
cargo run -- doctor                  # Print noninteractive system diagnostics
cargo run -- --help
cargo run -- --version
```

## Basic Workflow

1. Select a monitor.
2. Add, edit, copy, paste, or drag-reorder Detailed resolutions (or edit Standard timings or VRR limits).
3. Export the patched EDID, or choose Install/Update on a supported system.
4. Reboot.
5. Run `drmcru doctor` or click **Verify**.
6. If DRM/Hyprland exposes the mode, click **Switch Mode** or add the generated rule to your Hyprland config.

`Switch Mode` only activates modes already exposed by DRM/Hyprland; it does not inject new modes at runtime. Export writes only when the workspace has pending edits (including VRR changes or stereo-flag cleanup).

## Supported EDID Edits

- **Detailed Timing Descriptors (base and CTA-861)**: Add, edit, delete, reorder (drag rows in the GUI or `Up`/`Down` in the TUI), or copy/paste X11 modelines. Use Detailed timings for custom aspect ratios such as `1280x1080@240`.
- **Standard timings**: Add, edit, or delete base-block standard slots (fixed aspect ratios only).
- **EDID 1.4 VRR range**: Press `Shift+R` or click **VRR Range** to edit minimum and maximum refresh rates (1–510 Hz) when the EDID already contains a range-limits-only descriptor. HDMI FreeSync/Forum and DisplayID VRR blocks are read-only.
- **DisplayID Type I & Established timings**: Read-only inspection; double-click or clone any row into an editable Detailed timing.
- **Stereo cleanup**: Export and Install/Update clear stereo flags across all base and CTA detailed timings and repair block checksums while preserving sync polarity, interlace, physical size, and unrelated extension data.

## How Install & Update Work

Wayland compositors read modes from the kernel connector EDID rather than X11 modelines. `drmcru` configures the kernel parameter:

```text
drm.edid_firmware=DP-1:edid/drmcru_custom_DP-1.bin
```

On **Limine + `limine-mkinitcpio`**, Install/Update modifies:

- `/lib/firmware/edid/<name>.bin`
- `/etc/mkinitcpio.conf.d/20-drmcru.conf` (appends via `FILES+=(...)` and migrates legacy `/etc/mkinitcpio.conf` entries)
- `/boot/limine.conf`
- `/etc/limine-entry-tool.d/drmcru-edid.conf`
- `/etc/default/limine` (a marked block of consolidated EDID parameters)
- `/boot/drmcru-recovery` (previous kernel and images)

Before replacing live boot entries, `drmcru` backs up the boot partition and configuration, builds every kernel and fallback image in a staging directory, and verifies the embedded firmware and UKI command lines. Any failure restores all tracked files and boot images.

On **Omarchy `systemd-boot`**, Install/Update modifies:

- `/lib/firmware/edid/<name>.bin`
- `/etc/mkinitcpio.conf.d/20-drmcru.conf`
- `/etc/cmdline.d/drmcru-edid.conf` (one `drm.edid_firmware=` parameter per managed monitor)

It runs `omarchy-boot-rebuild`, verifies each image manifest and initramfs firmware in Omarchy's boot store, and runs `omarchy-boot-sync verify`. If any step fails, it restores the backups and rebuilds the previous images. Existing external `drm.edid_firmware=` parameters are rejected, and parameters migrated by Omarchy from Limine are adopted in `/etc/cmdline.d/drmcru-edid.conf`.

For all other bootloaders or initramfs setups, **Export** writes the patched EDID and a matching instructions file without touching system files.

## Recovery

If a custom mode fails but your desktop still works, switch back to a working mode, click **Uninstall**, and reboot.

- **Limine**: Select **drmcru recovery (before last change)** in the Limine menu to boot the kernel and images from before the last Install/Update or Uninstall, or edit `drm.edid_firmware=...` out of the boot command line for one boot and then run Uninstall.
- **Omarchy `systemd-boot`**: Select an earlier snapshot entry or `Omarchy (previous)` in the boot menu. When Omarchy Secure Boot is enabled, boot-time command-line editing is disabled (`editor no`), so use `Omarchy (previous)` or a snapshot rather than editing the kernel command line at boot.

Timestamped `.drmcru.*.bak` backups remain beside modified configuration files. If a failed transaction reports incomplete recovery, keep the reported temporary directory and repair `/boot` before rebooting.

## Hyprland Integration

When `hyprctl` is available, `drmcru` merges DRM connector state with `hyprctl monitors -j`, lists exposed modes, switches to exposed modes (trying `hyprctl keyword monitor` and falling back to `hyprctl eval 'hl.monitor(...)'` on Hyprland 0.55+), verifies the active mode, and inspects read-only `monitor=` and literal `hl.monitor({...})` rules across sourced configs and literal Lua modules. Generated rules match `hyprland.lua` when present or `hyprland.conf` otherwise. `drmcru` never edits your Hyprland config automatically.

## Troubleshooting

- Run `drmcru doctor` first and attach its output to bug reports.
- New EDID modes appear in Hyprland only after installing (or manually configuring) the override and rebooting.
- If `pkexec` shows no prompt, start a polkit authentication agent in your session.
- Internal eDP panels often reject non-native scanout dimensions; keep the panel's native resolution and adjust only refresh timings.
- Use `drmcru demo` to test the UI without touching real monitor state.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
