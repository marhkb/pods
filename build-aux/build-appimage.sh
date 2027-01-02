#!/bin/bash
# Build Pods as an AppImage.
#
# The script builds Pods with Meson into a staging AppDir (prefix /usr),
# then uses linuxdeploy together with the linuxdeploy GTK plugin to bundle
# the runtime libraries and libraries' resources (GLib schemas, GTK input
# modules, gdk-pixbuf loaders, ...) the application needs, and finally
# turns the AppDir into a single self-contained AppImage file.
#
# Prerequisites (in addition to the regular Meson build prerequisites):
# - pkg-config, glib-compile-schemas (glib2), file
# - GTK development files and librsvg development files (used by the
#   linuxdeploy GTK plugin), e.g. on Fedora:
#     dnf install pkgconf-pkg-config glib2-devel file gtk4-devel \
#       librsvg2-devel gobject-introspection-devel
# - network access to download linuxdeploy and the GTK plugin, unless
#   LINUXDEPLOY / PLUGIN_GTK point at tools that are already present
#
# Environment variables:
#   VERSION     Version stamped into the output file name
#               (default: version from meson.build)
#   PROFILE     Meson build profile (default: "default")
#   OUTPUT      Path of the resulting AppImage
#               (default: ./Pods-<version>-<arch>.AppImage)
#   BUILD_DIR   Meson build directory (default: ./_build-appimage)
#   APP_DIR     Staging AppDir (default: ./AppDir, recreated by this script)
#   TOOLS_DIR   Download directory for linuxdeploy
#               (default: ./_build-appimage-tools)
#   LINUXDEPLOY Path to a linuxdeploy binary/AppImage
#   PLUGIN_GTK  Path to the linuxdeploy GTK plugin script
#
# The resulting AppImage bundles everything except glibc and the GPU
# drivers, so it needs a glibc at least as new as the build system's.
# It runs unsandboxed: it can access the Podman/Docker sockets at
# /run/docker.sock and $XDG_RUNTIME_DIR/podman/podman.sock directly.

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
APP_ID=com.github.marhkb.Pods
ARCH=$(uname -m)

case "$ARCH" in
  x86_64 | aarch64) ;;
  *)
    echo "Unsupported architecture: $ARCH" >&2
    exit 1
    ;;
esac

if [[ -z "${VERSION:-}" ]]; then
  VERSION=$(sed -n "s/.*version: *'\([0-9][0-9.]*\)'.*/\1/p" "$ROOT/meson.build" | head -n 1)
fi
if [[ -z "$VERSION" ]]; then
  echo "Could not determine the Pods version from meson.build" >&2
  exit 1
fi

PROFILE=${PROFILE:-default}
OUTPUT=${OUTPUT:-"$ROOT/Pods-$VERSION-$ARCH.AppImage"}
BUILD_DIR=${BUILD_DIR:-"$ROOT/_build-appimage"}
APP_DIR=${APP_DIR:-"$ROOT/AppDir"}
TOOLS_DIR=${TOOLS_DIR:-"$ROOT/_build-appimage-tools"}
LINUXDEPLOY=${LINUXDEPLOY:-"$TOOLS_DIR/linuxdeploy-$ARCH.AppImage"}
PLUGIN_GTK=${PLUGIN_GTK:-"$TOOLS_DIR/linuxdeploy-plugin-gtk.sh"}

# Refuse to wipe the filesystem root or the repository itself, in case
# APP_DIR is set to something unexpected.
if [[ "$APP_DIR" == "/" || "$APP_DIR" == "$ROOT" ]]; then
  echo "Refusing to use APP_DIR=$APP_DIR" >&2
  exit 1
fi

# Fail early with an actionable message if a build tool is missing.
missing=()
for command in meson ninja cargo pkg-config glib-compile-schemas file curl; do
  if ! command -v "$command" > /dev/null 2>&1; then
    missing+=("$command")
  fi
done
if [[ ${#missing[@]} -gt 0 ]]; then
  echo "Missing required tools: ${missing[*]}" >&2
  echo "See the header of this script for the packages to install." >&2
  exit 1
fi

for package in gtk4 libadwaita-1 gtksourceview-5 vte-2.91-gtk4; do
  if ! pkg-config --exists "$package" 2> /dev/null; then
    echo "pkg-config package not found: $package" >&2
    echo "Install the development packages for GTK 4, libadwaita," >&2
    echo "GtkSourceView 5 and VTE (see the Meson prerequisites in README.md)." >&2
    exit 1
  fi
done

mkdir -p "$TOOLS_DIR"

# linuxdeploy upstream only distributes its tooling as x86_64 AppImages.
if [[ "$ARCH" != "x86_64" && ! -x "$LINUXDEPLOY" ]]; then
  echo "No prebuilt linuxdeploy for $ARCH; set LINUXDEPLOY to a linuxdeploy binary." >&2
  exit 1
fi

if [[ ! -x "$LINUXDEPLOY" ]]; then
  echo "Downloading linuxdeploy..."
  curl -fL -o "$LINUXDEPLOY" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage"
  chmod +x "$LINUXDEPLOY"
fi

if [[ ! -x "$PLUGIN_GTK" ]]; then
  echo "Downloading the linuxdeploy GTK plugin..."
  curl -fL -o "$PLUGIN_GTK" \
    "https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh"
  chmod +x "$PLUGIN_GTK"
fi

# Build and install into the staging AppDir. The AppDir layout mirrors a
# system prefix (/usr), which is also what src/main.rs expects when it
# resolves the bundled resources relative to $APPDIR.
echo "Building Pods ($VERSION, profile: $PROFILE)..."
if [[ -d "$BUILD_DIR/meson-private" ]]; then
  meson setup --reconfigure "$BUILD_DIR" --prefix=/usr -Dprofile="$PROFILE"
else
  meson setup "$BUILD_DIR" --prefix=/usr --buildtype=release -Dprofile="$PROFILE"
fi
ninja -C "$BUILD_DIR"

echo "Installing into $APP_DIR..."
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR"
meson install -C "$BUILD_DIR" --destdir "$APP_DIR"

DESKTOP_FILE=$(find "$APP_DIR/usr/share/applications" -name '*.desktop' -print -quit)
EXECUTABLE="$APP_DIR/usr/bin/pods"
if [[ -z "$DESKTOP_FILE" || ! -x "$EXECUTABLE" ]]; then
  echo "Meson install did not produce the expected desktop file and executable." >&2
  exit 1
fi
APP_ID=$(basename "$DESKTOP_FILE" .desktop)

# Make sure the bundled GSettings schema is compiled. The linuxdeploy GTK
# plugin copies the system schemas next to it and recompiles the directory
# afterwards, so both sets of schemas end up in the AppImage.
glib-compile-schemas "$APP_DIR/usr/share/glib-2.0/schemas"

# linuxdeploy wants a raster icon for the AppDir root if one is available.
ICON_FILE="$APP_DIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
if command -v rsvg-convert > /dev/null 2>&1; then
  rsvg-convert -w 512 -h 512 "$ICON_FILE" -o "$APP_DIR/$APP_ID.png"
  ICON_FILE="$APP_DIR/$APP_ID.png"
fi

echo "Bundling libraries with linuxdeploy (GTK plugin)..."
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH
export DEPLOY_GTK_VERSION=4
unset APPDIR || true

find "$ROOT" -maxdepth 1 -name '*.AppImage' ! -name 'linuxdeploy-*' -delete || true
(
  cd "$ROOT"
  "$LINUXDEPLOY" \
    --appdir "$APP_DIR" \
    --executable "$EXECUTABLE" \
    --desktop-file "$DESKTOP_FILE" \
    --icon-file "$ICON_FILE" \
    --plugin gtk \
    --output appimage
)

generated=$(find "$ROOT" -maxdepth 1 -name '*.AppImage' ! -name 'linuxdeploy-*' -print -quit)
if [[ -z "$generated" ]]; then
  echo "linuxdeploy did not produce an AppImage in $ROOT" >&2
  exit 1
fi
mv -f "$generated" "$OUTPUT"
chmod +x "$OUTPUT"

# Smoke test: extracting the AppImage must yield a runnable layout.
smoke_dir=$(mktemp -d)
trap 'rm -rf "$smoke_dir"' EXIT
(
  cd "$smoke_dir"
  "$OUTPUT" --appimage-extract > /dev/null
  test -x squashfs-root/AppRun
  test -x squashfs-root/usr/bin/pods
  test -f squashfs-root/usr/share/pods/resources.gresource
  test -f squashfs-root/"$APP_ID.desktop"
)

echo "AppImage written to $OUTPUT"
