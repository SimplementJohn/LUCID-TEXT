#!/usr/bin/env bash
# Makes the .deb and the AppImage of a built program:
#
#     packaging/linux/package.sh target/release/lucid-text 0.1.0 dist
#
# Needs dpkg-dev, squashfs-tools and curl. build.yml runs it on the oldest Ubuntu we support: a program only runs with
# the C library it was linked with, or a newer one.
set -euo pipefail

program="$(realpath "$1")"
version="$2"
mkdir -p "$3"
out="$(realpath "$3")"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The start of an AppImage. It mounts the rest, and needs no library of the system.
RUNTIME_VERSION=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# The same files in both, under the folder $1.
files() {
  install -Dm755 "$program" "$1/usr/bin/lucid-text"
  strip --strip-unneeded "$1/usr/bin/lucid-text"
  install -Dm644 "$here/lucid-text.desktop" "$1/usr/share/applications/lucid-text.desktop"
  for size in 256 512; do
    install -Dm644 "$root/crates/app/assets/icon/lucid-text-$size.png" \
      "$1/usr/share/icons/hicolor/${size}x$size/apps/lucid-text.png"
  done
}

deb() {
  local folder="$work/deb" package="$out/lucid-text-$version-linux-x64.deb"
  files "$folder"
  local doc="$folder/usr/share/doc/lucid-text"
  install -Dm644 "$root/LICENSE" "$doc/copyright"
  cat "$root/NOTICE" >> "$doc/copyright"
  mkdir -p "$folder/usr/share/man/man1"
  gzip -9n < "$here/lucid-text.1" > "$folder/usr/share/man/man1/lucid-text.1.gz"
  chmod 644 "$folder/usr/share/man/man1/lucid-text.1.gz"

  # What the program is linked with. It opens Vulkan by itself, so that is not in the list.
  mkdir -p "$work/shlibs/debian"
  printf 'Source: lucid-text\n\nPackage: lucid-text\nArchitecture: amd64\n' > "$work/shlibs/debian/control"
  local libraries
  libraries="$(cd "$work/shlibs" && dpkg-shlibdeps -O "$folder/usr/bin/lucid-text" | sed 's/^shlibs:Depends=//')"

  mkdir "$folder/DEBIAN"
  cat > "$folder/DEBIAN/control" <<CONTROL
Package: lucid-text
Version: ${version/-/\~}
Architecture: amd64
Maintainer: The LUCID-TEXT contributors <noreply@github.com>
Installed-Size: $(du -sk --exclude DEBIAN "$folder" | cut -f1)
Depends: $libraries, libvulkan1, xdg-utils
Recommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal
Section: editors
Priority: optional
Homepage: https://github.com/SimplementJohn/LUCID-TEXT
Description: very fast text editor with a Markdown preview
 LUCID-TEXT opens text files of any kind in tabs. A Markdown file can have its
 preview beside the text, and both scroll together.
 .
 It is not affiliated with Sublime HQ.
CONTROL
  (cd "$folder" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
  # The menus are refreshed by the triggers of the package that owns them.
  dpkg-deb --root-owner-group -Zxz --build "$folder" "$package"
}

app_image() {
  local folder="$work/AppDir" image="$out/lucid-text-$version-linux-x64.AppImage"
  files "$folder"
  # Every desktop has the others: they are on the list of the AppImage project of what not to bring along.
  local library
  for library in $(ldd "$folder/usr/bin/lucid-text" | awk '{print $3}' | grep -E '/lib(xkbcommon|xkbcommon-x11|xcb-xkb)\.so'); do
    install -Dm644 "$library" "$folder/usr/lib/$(basename "$library")"
  done
  cp "$folder/usr/share/icons/hicolor/256x256/apps/lucid-text.png" "$folder/lucid-text.png"
  ln -s lucid-text.png "$folder/.DirIcon"
  cp "$here/lucid-text.desktop" "$folder/lucid-text.desktop"
  cat > "$folder/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
# Of the three libraries here, ours are used rather than those of the system.
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$here/usr/lib"
exec "$here/usr/bin/lucid-text" "$@"
RUN
  chmod 755 "$folder/AppRun"
  curl --proto '=https' --tlsv1.2 --retry 5 -fsSL -o "$work/runtime" \
    "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-x86_64"
  echo "$RUNTIME_SHA256  $work/runtime" | sha256sum -c -
  mksquashfs "$folder" "$work/files" -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
  cat "$work/runtime" "$work/files" > "$image"
  chmod 755 "$image"
}

deb
app_image
ls -l "$out"
