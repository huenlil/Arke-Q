#!/bin/sh
# Packages a Linux release build of Arke (one program, several wrappers):
#
#   packaging/linux/bundle.sh <version> <x86_64|aarch64> <path to the arke program> <out dir>
#
# - Arke-Q-<version>-linux-<arch>.tar.gz: Arke-Q.app/ with bin/Arke-Q, bin/Arke-Q-q-video-host (Quick
#   Look's video player, built beside arke: crates/video-host), the menu entry, the icons and
#   the license texts. install.sh puts it in ~/.local; Arke updates itself from it (update.rs).
# - with nFPM on the PATH (or NFPM naming it): the same program as
#   Arke-Q-<version>-linux-<arch>.deb, .rpm and .pkg.tar.zst (nfpm.yaml). Those also hold
#   /usr/share/arke-q/packaged-by, so Arke leaves their updates to the package manager.
#   ARKE_REQUIRE_PACKAGES=1 makes a missing nFPM an error (the release workflow sets it).
#
# The menu entry comes from the program itself (`arke --desktop-entry`), in all of Arke's
# languages, so the program must run here: build on the architecture it is for.
# `cargo xtask build` runs this after compiling; it writes the .sha256 files.
set -eu

if [ "$#" -ne 4 ]; then
    echo "usage: $0 <version> <x86_64|aarch64> <arke program> <out dir>" >&2
    exit 2
fi
version=$1
arch=$2
program=$3
dist=$4

case "$arch" in
    x86_64) nfpm_arch=amd64 ;;
    aarch64) nfpm_arch=arm64 ;;
    *)
        echo "bundle.sh: unknown architecture $arch (x86_64 or aarch64)" >&2
        exit 2
        ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
mkdir -p "$dist"
dist=$(cd "$dist" && pwd)
app_id=io.github.huenlil.Arke-Q
name="Arke-Q-$version-linux-$arch"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM
app="$work/Arke-Q.app"

install -Dm755 "$program" "$app/bin/Arke-Q"
# Plays Quick Look's videos with GStreamer, which only it links: without GStreamer it doesn't
# start and Arke shows videos' poster frames instead. Arke looks for it beside itself.
video_host="$(dirname "$program")/arke-q-video-host"
[ -f "$video_host" ] || {
    echo "bundle.sh: no $video_host (cargo build -p arke-video-host)" >&2
    exit 1
}
install -Dm755 "$video_host" "$app/bin/Arke-Q-q-video-host"
"$app/bin/Arke-Q" --desktop-entry >"$work/entry.desktop"
install -Dm644 "$work/entry.desktop" "$app/share/applications/$app_id.desktop"
# The polkit action for "Continue as administrator" (`arke --admin-helper` as root), for the
# packages to install; install.sh leaves it out (it names /usr/bin/Arke-Q, see README.md).
"$app/bin/Arke-Q" --polkit-policy >"$work/arke-q.policy"
install -Dm644 "$work/arke-q.policy" "$app/share/polkit-1/actions/$app_id.policy"
# What software centers show (AppStream), with this release in it.
epoch=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct 2>/dev/null || date +%s)}
release_date=$(date -u -d "@$epoch" +%Y-%m-%d)
sed -e "s/@VERSION@/$version/" -e "s/@DATE@/$release_date/" \
    "$here/$app_id.metainfo.xml" >"$work/metainfo.xml"
install -Dm644 "$work/metainfo.xml" "$app/share/metainfo/$app_id.metainfo.xml"
for size in 48 128 256; do
    # The PNG icons may be absent (text-only repo state); the scalable SVG
    # below still ships. Regenerate with: cargo run -p genicon
    if [ -f "$here/icons/arke-q-$size.png" ]; then
        install -Dm644 "$here/icons/arke-q-$size.png" \
            "$app/share/icons/hicolor/${size}x$size/apps/$app_id.png"
    else
        echo "warning: icons/arke-q-$size.png missing, skipping" >&2
    fi
done
install -Dm644 "$root/crates/app/assets/brand/arke-q.svg" \
    "$app/share/icons/hicolor/scalable/apps/$app_id.svg"
for doc in LICENSE THIRD_PARTY_LICENSES.md THIRD_PARTY_NOTICES.md; do
    install -Dm644 "$root/$doc" "$app/share/doc/arke-q/$doc"
done

# The same bytes for the same input: fixed owner, order and times, and gzip without a name or
# time stamp.
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$epoch" \
    -C "$work" -cf - Arke-Q.app | gzip -9n >"$dist/$name.tar.gz"
echo "bundle.sh: $dist/$name.tar.gz"

nfpm=${NFPM:-nfpm}
if ! command -v "$nfpm" >/dev/null 2>&1; then
    if [ -n "${ARKE_REQUIRE_PACKAGES:-}" ]; then
        echo "bundle.sh: nFPM not found (install it or set NFPM)" >&2
        exit 1
    fi
    echo "bundle.sh: (nFPM not found: no .deb, .rpm or Arch package)"
    exit 0
fi
for packager in deb rpm archlinux; do
    package_version=$version
    case "$packager" in
        archlinux)
            extension=pkg.tar.zst
            # nFPM's Arch packages drop a prerelease, so 0.13.0-rc.1 would be 0.13.0, the same
            # as the release. Without the hyphen it is kept, and pacman puts letters after the
            # number before it: 0.13.0nightly.… < 0.13.0rc.1 < 0.13.0.
            case "$version" in
                *-*) package_version="${version%%-*}${version#*-}" ;;
            esac
            ;;
        *) extension=$packager ;;
    esac
    ARKE_VERSION=$package_version ARKE_NFPM_ARCH=$nfpm_arch ARKE_APP_DIR=$app ARKE_PACKAGING=$here \
        SOURCE_DATE_EPOCH=$epoch \
        "$nfpm" package --config "$here/nfpm.yaml" --packager "$packager" \
        --target "$dist/$name.$extension"
done
