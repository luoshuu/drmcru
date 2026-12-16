#!/usr/bin/env bash
set -euo pipefail

pkgname="drmcru"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
target_triple="${TARGET_TRIPLE:-$(rustc -vV | sed -n 's/^host: //p')}"
musl_target="${MUSL_TARGET:-x86_64-unknown-linux-musl}"
build_musl_tui="${BUILD_MUSL_TUI:-auto}"
dist_dir="dist"

if [[ -z "$version" ]]; then
    echo "Could not read package version from Cargo.toml" >&2
    exit 1
fi

mkdir -p "$dist_dir"

cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo clippy --all-targets --no-default-features --features tui --locked -- -D warnings
cargo test --no-default-features --features tui --locked
cargo clippy --all-targets --no-default-features --features gui --locked -- -D warnings
cargo test --no-default-features --features gui --locked
cargo clippy --all-targets --no-default-features --locked -- -D warnings
cargo test --no-default-features --locked
if command -v cargo-deny >/dev/null 2>&1; then
    cargo deny check
else
    echo "Skipping cargo-deny (not installed); CI runs the dependency audit." >&2
fi
cargo package --allow-dirty --no-verify --offline

cargo build --release --locked --target "$target_triple"

gui_name="${pkgname}-${version}-${target_triple}"
cp "target/${target_triple}/release/${pkgname}" "${dist_dir}/${gui_name}"
cp "packaging/desktop/${pkgname}.desktop" "${dist_dir}/${pkgname}.desktop"
cp "assets/${pkgname}.svg" "${dist_dir}/${pkgname}.svg"

artifacts=(
    "$gui_name"
    "${pkgname}.desktop"
    "${pkgname}.svg"
)

should_build_musl=0
if [[ "$build_musl_tui" == "1" ]]; then
    should_build_musl=1
elif [[ "$build_musl_tui" == "auto" ]]; then
    if rustup target list --installed 2>/dev/null | grep -qx "$musl_target"; then
        should_build_musl=1
    fi
fi

if [[ "$should_build_musl" == "1" ]]; then
    cargo build --release --locked --no-default-features --features tui --target "$musl_target"
    tui_name="${pkgname}-${version}-tui-${musl_target}"
    cp "target/${musl_target}/release/${pkgname}" "${dist_dir}/${tui_name}"
    artifacts+=("$tui_name")
else
    echo "Skipping static musl TUI build (set BUILD_MUSL_TUI=1 with ${musl_target} installed to build it)." >&2
fi

(
    cd "$dist_dir"
    sha256sum "${artifacts[@]}" > "SHA256SUMS"
)

echo "Created release artifacts:"
for artifact in "${artifacts[@]}"; do
    echo "  ${dist_dir}/${artifact}"
done
echo "  ${dist_dir}/SHA256SUMS"
echo
echo "Verify checksums with: (cd ${dist_dir} && sha256sum -c SHA256SUMS)"
