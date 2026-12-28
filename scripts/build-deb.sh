#!/bin/sh
# Builds dist/ztop_<version>_<arch>.deb from the release binary.
set -eu

cd "$(dirname "$0")/.."
cargo build --release --locked

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

install -Dm755 target/release/ztop "$root/usr/bin/ztop"
install -Dm644 README.md "$root/usr/share/doc/ztop/README.md"
install -Dm644 LICENSE "$root/usr/share/doc/ztop/copyright"
install -d "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: ztop
Version: $version
Section: utils
Priority: optional
Architecture: $arch
Depends: libc6, libgcc-s1
Maintainer: Zerbaib <zerbaib@proton.me>
Homepage: https://github.com/Zerbaib/ZTop
Description: btop-style system monitor in the Zerbaib theme
 Shows CPU, memory, disk, network and process activity in the terminal.
EOF

mkdir -p dist
dpkg-deb --root-owner-group --build "$root" "dist/ztop_${version}_${arch}.deb"
