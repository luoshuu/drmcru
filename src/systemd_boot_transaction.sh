# Omarchy systemd-boot: every boot image is built by omarchy-boot-rebuild from
# /etc/kernel/cmdline, Omarchy's defaults and /etc/cmdline.d/*.conf, and kept
# in Omarchy's boot store with the command line it was built with. drmcru owns
# one drop-in there, holding the single drm.edid_firmware= parameter for every
# monitor it manages. The generated prologue supplies paths, the plan and the
# literal config editors.
set -Eeuo pipefail
shopt -s nullglob
shopt -s inherit_errexit
declare -a BACKUP_ORIGINALS=() BACKUP_PATHS=() NEW_PATHS=() NEW_DIRS=()
TX=""; MUTATED=0; REBUILT=0; COMMITTED=0; PACKAGE_LOCK_OWNED=0
BACKUP_SUFFIX=".drmcru.$(date +%Y%m%d-%H%M%S-%N)-$$.bak"

finish() {
    local status="$?" failed=0 i
    trap - EXIT HUP INT TERM
    set +e
    if [ "$COMMITTED" -eq 0 ] && [ "$MUTATED" -eq 1 ]; then
        for ((i=${#BACKUP_ORIGINALS[@]} - 1; i >= 0; i--)); do
            cp -a --remove-destination -- "${BACKUP_PATHS[$i]}" "${BACKUP_ORIGINALS[$i]}" || failed=1
            cmp -s -- "${BACKUP_PATHS[$i]}" "${BACKUP_ORIGINALS[$i]}" || failed=1
        done
        for i in "${NEW_PATHS[@]}"; do rm -f -- "$i" || failed=1; done
        for ((i=${#NEW_DIRS[@]} - 1; i >= 0; i--)); do rmdir -- "${NEW_DIRS[$i]}" 2>/dev/null || true; done
        # Omarchy drops boot images nothing refers to, so the previous ones
        # may be gone: build them again from the restored configuration.
        if [ "$REBUILT" -eq 1 ] && [ "$failed" -eq 0 ]; then
            echo "[..] Rebuilding boot images from the restored configuration" >&2
            "$BOOT_REBUILD_BIN" >&2 || failed=1
            [ "$failed" -ne 0 ] || "$BOOT_SYNC_BIN" verify >&2 || failed=1
        fi
        if [ "$failed" -eq 0 ]; then
            for i in "${BACKUP_PATHS[@]}"; do rm -f -- "$i" || true; done
            echo "[OK] Restored configuration, firmware and boot images after failure" >&2
        else
            echo "[ERR] Recovery was incomplete. Do not reboot before omarchy-boot-rebuild succeeds. Backups end in $BACKUP_SUFFIX" >&2
            status=1
        fi
    fi
    if [ "$PACKAGE_LOCK_OWNED" -eq 1 ] && [ "$(cat "$PACKAGE_LOCK" 2>/dev/null)" = "drmcru-$$" ]; then rm -f -- "$PACKAGE_LOCK"; fi
    if [ -n "$TX" ] && [ "$failed" -eq 0 ]; then rm -rf -- "$TX"; fi
    # pkexec reserves 126 (dialog dismissed) and 127 (not authorized).
    case "$status" in 126|127) status=1 ;; esac
    exit "$status"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

edid_parameters() { { printf '%s\n' "$1" | grep -oE '(^|[[:space:]])["'\'']?drm\.edid_firmware=' || true; } | wc -l; }

check_image() {
    local image="$1" name="$2" extract="$TX/extract" file actual resolved
    [ -s "$image" ] || die "Boot image $name has no initramfs"
    rm -rf -- "$extract"; mkdir -- "$extract"
    (cd "$extract"; "$LSINITCPIO_BIN" --extract "$image" >/dev/null)
    for file in "${FIRMWARE_FILES[@]}"; do
        actual="$extract/usr/lib/firmware/$file"
        [ -e "$actual" ] || actual="$extract/lib/firmware/$file"
        resolved="$(realpath -e -- "$actual")" || die "Boot image $name lacks firmware: $file"
        [[ "$resolved" == "$extract/"* ]] || die "Firmware escapes extracted image: $file"
        cmp -s -- "$TX/firmware/$file" "$resolved" || die "Boot image $name contains missing or outdated firmware: $file"
    done
    if [ "$OPERATION" = remove ] && [ "$KEEP_FIRMWARE" -eq 0 ]; then
        [ ! -e "$extract/usr/lib/firmware/edid/$EDID_NAME" ] && [ ! -e "$extract/lib/firmware/edid/$EDID_NAME" ] || die "Boot image $name still contains the removed EDID"
    fi
    rm -rf -- "$extract"
}

# Validate the supported stack before touching configuration or firmware.
[ "$(id -u)" -eq 0 ] || die "This installer must run as root"
[[ "$CONNECTOR" =~ ^[A-Za-z0-9._-]+$ && "$EDID_NAME" =~ ^[A-Za-z0-9._-]+$ && "$EDID_NAME" != . && "$EDID_NAME" != .. ]] || die "Unsafe connector or EDID file name"
for tool in mkinitcpio pacman sha256sum realpath; do
    command -v "$tool" >/dev/null || die "$tool is required for verified automatic installation; use Export on this system"
done
for tool in "$LSINITCPIO_BIN" "$BOOT_BACKEND_BIN" "$BOOT_SYNC_BIN" "$BOOT_REBUILD_BIN"; do
    [ -x "$tool" ] || die "Verified installation tool is missing: $tool"
done
managed="$("$BOOT_BACKEND_BIN" --managed)" || die "Could not ask Omarchy which boot loader it manages"
[ "$managed" = systemd-boot ] || die "Omarchy is not booting only through systemd-boot (it manages: ${managed//$'\n'/, }); finish the boot loader switch first or use Export"
[ -f "$MKINIT" ] && [ ! -L "$MKINIT" ] || die "/etc/mkinitcpio.conf not found or not a regular file"
[ -d "$BOOT_STORE/current" ] || die "Omarchy's boot store was not found at $BOOT_STORE"
[ "$OPERATION" != add ] || { [ -f "$EDID_SOURCE" ] && [ ! -L "$EDID_SOURCE" ] && [ -s "$EDID_SOURCE" ]; } || die "EDID source must be a non-empty regular file: $EDID_SOURCE"
for directory in "$MKINIT_DROPIN_DIR" "$CMDLINE_DIR" "${FIRMWARE_TARGET%/*}"; do
    [ ! -L "$directory" ] || die "Managed directory is a symlink: $directory"
done
for path in "$MKINIT" "$MKINIT_DROPIN" "$CMDLINE_DROPIN" "$FIRMWARE_TARGET"; do
    [ ! -L "$path" ] || die "Configuration or firmware is a symlink: $path"
done
[ ! -e "$CMDLINE_DROPIN" ] || [ -f "$CMDLINE_DROPIN" ] || die "$CMDLINE_DROPIN must be a regular configuration file"
if [ "$OPERATION" = add ]; then check_mapping "$CONNECTOR:edid/$EDID_NAME"; fi
check_mkinitcpio_dropins
(set -o noclobber; printf 'drmcru-%s' "$$" > "$PACKAGE_LOCK") 2>/dev/null || die "A package transaction is running"
PACKAGE_LOCK_OWNED=1
TX="$(mktemp -d "$TRANSACTION_ROOT/drmcru-boot.XXXXXXXX")"; chmod 700 "$TX"
mkdir -- "$TX/firmware"
if [ "$OPERATION" = add ]; then
    head -c 32769 -- "$EDID_SOURCE" > "$TX/edid.bin"
    edid_size="$(stat -c %s "$TX/edid.bin")"
    [ "$edid_size" -gt 0 ] && [ "$edid_size" -le 32768 ] || die "EDID source exceeds maximum 32 KiB EDID size"
    if [ -n "${EDID_SHA256:-}" ]; then
        edid_actual_hash="$(sha256sum "$TX/edid.bin" | cut -d ' ' -f1)"
        [ "$edid_actual_hash" = "$EDID_SHA256" ] || die "EDID source changed during authorization"
    fi
fi

# drmcru's drop-in may hold nothing but EDID mappings; anything else is the
# user's and must not be rewritten.
owned=""
if [ -f "$CMDLINE_DROPIN" ]; then
    owned="$(grep -v '^[[:space:]]*#' "$CMDLINE_DROPIN" | tr -s '[:space:]' ' ' | sed 's/^ //; s/ $//')" || true
fi
[ -z "$(printf '%s\n' "$owned" | awk -v operation=strip "$CMDLINE_AWK")" ] || die "$CMDLINE_DROPIN holds settings other than drm.edid_firmware; move them to another /etc/cmdline.d file first"
# The kernel honours only the last drm.edid_firmware=, so no other source may set one.
assembled="$("$BOOT_SYNC_BIN" cmdline)" || die "Could not read Omarchy's kernel command line"
[ "$(edid_parameters "$assembled")" -eq "$(edid_parameters "$owned")" ] || die "Another kernel command-line source sets drm.edid_firmware; remove it there or use Export"
updated="$(printf '%s\n' "$owned" | awk -v operation="$OPERATION" -v connector="$CONNECTOR" -v firmware="edid/$EDID_NAME" "$CMDLINE_AWK")"
mappings="$(printf '%s\n' "$updated" | awk -v operation=mappings "$CMDLINE_AWK")"
KEEP_FIRMWARE=0; declare -a FIRMWARE_FILES=()
while IFS= read -r mapping; do
    [ -n "$mapping" ] || continue
    check_mapping "$mapping"
    FIRMWARE_FILES+=("${mapping#*:}")
    [ "${mapping#*:}" != "edid/$EDID_NAME" ] || KEEP_FIRMWARE=1
done <<< "$mappings"

for directory in "$CMDLINE_DIR" "$MKINIT_DROPIN_DIR" "${FIRMWARE_TARGET%/*}"; do
    if [ ! -d "$directory" ]; then NEW_DIRS+=("$directory"); fi
done
MUTATED=1
backup_file "$CMDLINE_DROPIN"
if [ -n "$updated" ]; then
    mkdir -p -- "$CMDLINE_DIR"
    printf '# EDID overrides managed by drmcru: one mapping per connector.\n%s\n' "$updated" > "$TX/cmdline-dropin"
    install -m 0644 -- "$TX/cmdline-dropin" "$CMDLINE_DROPIN"
else
    rm -f -- "$CMDLINE_DROPIN"
fi
if [ "$OPERATION" = add ]; then
    backup_file "$FIRMWARE_TARGET"
    install -D -m 0644 -- "$TX/edid.bin" "$FIRMWARE_TARGET"
elif [ "$KEEP_FIRMWARE" -eq 0 ]; then
    backup_file "$FIRMWARE_TARGET"
    rm -f -- "$FIRMWARE_TARGET"
    update_mkinitcpio_dropin remove
fi
remove_legacy_mkinitcpio_entry
# Every referenced firmware file must be in the initramfs the kernel loads it from.
for file in "${FIRMWARE_FILES[@]}"; do
    [ -f "$FIRMWARE_ROOT/$file" ] || die "Referenced EDID firmware is missing: $file"
    # Images are checked against this snapshot, not the mutable installed copy.
    mkdir -p -- "$TX/firmware/${file%/*}"
    cp -- "$FIRMWARE_ROOT/$file" "$TX/firmware/$file"
    if [ "$OPERATION" = add ] && [ "$file" = "edid/$EDID_NAME" ]; then
        cmp -s -- "$TX/edid.bin" "$TX/firmware/$file" || die "Installed EDID firmware differs from the authorized file"
    fi
    append_firmware() { local FIRMWARE_TARGET="$FIRMWARE_ROOT/$file"; update_mkinitcpio_dropin add; }
    append_firmware
done
expected="$("$BOOT_SYNC_BIN" cmdline)" || die "Could not read Omarchy's kernel command line"
[ "$(printf '%s\n' "$expected" | awk -v operation=mappings "$CMDLINE_AWK")" = "$mappings" ] || die "The assembled kernel command line does not carry the expected EDID mappings"

REBUILT=1
"$BOOT_REBUILD_BIN" || die "omarchy-boot-rebuild failed"
store="$(realpath -e -- "$BOOT_STORE")"
images=0
for link in "$BOOT_STORE/current/"*; do
    [ -L "$link" ] || continue
    name="${link##*/}"
    image="$(realpath -e -- "$link")" || die "Boot image for $name is missing"
    [[ "$image" == "$store/images/"* ]] || die "Boot image for $name is outside Omarchy's boot store"
    built="$(sed -n 's/^CMDLINE=//p' "$image/manifest" | tail -n 1)"
    [ "$built" = "$expected" ] || die "Boot image for $name was built with a different kernel command line"
    check_image "$image/initramfs.img" "$name"
    images=$((images + 1))
done
[ "$images" -gt 0 ] || die "omarchy-boot-rebuild produced no boot images"
"$BOOT_SYNC_BIN" verify || die "Omarchy could not verify the published boot images"
while IFS= read -r -d '' path; do
    file="${path#"$TX/firmware/"}"
    cmp -s -- "$path" "$FIRMWARE_ROOT/$file" || die "A boot hook changed verified firmware: $file"
done < <(find "$TX/firmware" -type f -print0)
if [ "$OPERATION" = add ]; then check_mapping "$CONNECTOR:edid/$EDID_NAME"; fi
sync
COMMITTED=1
echo "[OK] $images boot image(s) rebuilt and verified with the EDID changes."
echo "Snapshot entries in the boot menu keep the boot images they were taken with."
echo "Reboot to activate the EDID changes."
