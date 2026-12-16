# Shared by both boot transactions. The generated prologue supplies DRM_ROOT,
# OPERATION and CONNECTOR; the caller declares the backup arrays.
BACKUP_SUFFIX=".drmcru.$(date +%Y%m%d-%H%M%S-%N)-$$.bak"
die() { echo "[ERR] $*" >&2; exit 1; }

backup_file() {
    local file="$1" previous
    [ ! -L "$file" ] || die "Configuration or firmware is a symlink: $file"
    for previous in "${BACKUP_ORIGINALS[@]}" "${NEW_PATHS[@]}"; do [ "$previous" != "$file" ] || return 0; done
    if [ -e "$file" ]; then
        [ -f "$file" ] && [ ! -L "$file" ] || die "Not a regular configuration file: $file"
        cp -a -- "$file" "$file$BACKUP_SUFFIX"
        BACKUP_ORIGINALS+=("$file"); BACKUP_PATHS+=("$file$BACKUP_SUFFIX")
    else
        NEW_PATHS+=("$file")
    fi
}

check_mapping() {
    local mapping="$1" name file path other
    name="${mapping%%:*}"; file="${mapping#*:}"
    if [ "$mapping" = "$file" ]; then name=""; fi
    [[ "$file" =~ ^[A-Za-z0-9_./-]+$ ]] && [[ "$file" != /* && "/$file/" != *"/../"* && "/$file/" != *"/./"* ]] || die "Unsafe firmware mapping: $mapping"
    if [ -n "$name" ]; then
        [[ "$name" =~ ^[A-Za-z0-9._-]+$ ]] || die "Unsafe connector name: $name"
        local matches=0
        for path in "$DRM_ROOT"/card*-*/status; do
            other="${path%/status}"; other="${other##*/}"; other="${other#*-}"
            if [[ "$other" == "$name"* ]]; then
                [ "$other" = "$name" ] || die "Connector mapping $name also matches $other in Linux"
                matches=$((matches + 1))
            fi
        done
        [ "$matches" -le 1 ] || die "Connector $name exists on multiple DRM devices"
        if [ "$OPERATION" = add ] && [ "$name" = "$CONNECTOR" ]; then
            [ "$matches" -eq 1 ] || die "Connector $name is no longer available"
        fi
    fi
}
