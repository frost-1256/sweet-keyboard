#!/usr/bin/env bash
set -euo pipefail

# Packages Sweet Keyboard for Linux (OSK binary, settings GUI, desktop entries,
# systemd user unit, udev rule, config example, license, and install.sh) into
# a portable .tar.gz archive.
#
# Usage: scripts/package-linux.sh [arch] [output-tarball]
# Example: scripts/package-linux.sh x86_64 out/SweetKeyboard-Linux-x86_64.tar.gz

ARCH="${1:-$(uname -m)}"
OUT="${2:-out/SweetKeyboard-Linux-${ARCH}.tar.gz}"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_ROOT="$STAGE_DIR/sweet-keyboard-linux-${ARCH}"
mkdir -p "$PKG_ROOT/files/bin" \
    "$PKG_ROOT/files/share/applications" \
    "$PKG_ROOT/files/share/sweet-keyboard" \
    "$(dirname "$OUT")"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

if [ "${SKIP_BUILD:-0}" != "1" ]; then
    cargo build --locked --release \
        -p sweet-keyboard --bin sweet-keyboard \
        -p sweet-keyboard-settings --bin sweet-keyboard-settings
fi

install -Dm755 "$CARGO_TARGET_DIR/release/sweet-keyboard" "$PKG_ROOT/files/bin/sweet-keyboard"
install -Dm755 "$CARGO_TARGET_DIR/release/sweet-keyboard-settings" "$PKG_ROOT/files/bin/sweet-keyboard-settings"

# Drop debug line tables while keeping function symbols for backtraces.
if command -v strip >/dev/null 2>&1; then
    strip --strip-debug \
        "$PKG_ROOT/files/bin/sweet-keyboard" \
        "$PKG_ROOT/files/bin/sweet-keyboard-settings"
fi

install -Dm644 data/sweet-keyboard.desktop "$PKG_ROOT/files/share/applications/sweet-keyboard.desktop"
install -Dm644 data/sweet-keyboard-settings.desktop "$PKG_ROOT/files/share/applications/sweet-keyboard-settings.desktop"
install -Dm644 data/config.example.toml "$PKG_ROOT/files/share/sweet-keyboard/config.example.toml"
install -Dm644 data/sweet-keyboard.service "$PKG_ROOT/files/share/sweet-keyboard/sweet-keyboard.service"
install -Dm644 data/99-sweet-keyboard-uinput.rules "$PKG_ROOT/files/share/sweet-keyboard/99-sweet-keyboard-uinput.rules"
install -Dm644 LICENSE "$PKG_ROOT/files/share/sweet-keyboard/LICENSE"
install -Dm644 README.md "$PKG_ROOT/README.md"
install -Dm644 LICENSE "$PKG_ROOT/LICENSE"

cat > "$PKG_ROOT/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

if [ "$(id -u)" -eq 0 ]; then
    PREFIX="/usr/local"
else
    PREFIX="${HOME}/.local"
fi
UNINSTALL=0
INSTALL_UDEV=1

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            PREFIX="$2"
            shift 2
            ;;
        --no-udev)
            INSTALL_UDEV=0
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        -h|--help)
            cat <<USAGE
Usage: $0 [--prefix DIR] [--no-udev] [--uninstall]

Options:
  --prefix DIR   Install prefix (default: /usr/local as root, ~/.local as user)
  --no-udev      Skip installing /etc/udev/rules.d/99-sweet-keyboard-uinput.rules
  --uninstall    Remove Sweet Keyboard files from PREFIX
USAGE
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ "$UNINSTALL" -eq 1 ]; then
    rm -f \
        "${PREFIX}/bin/sweet-keyboard" \
        "${PREFIX}/bin/sweet-keyboard-settings" \
        "${PREFIX}/share/applications/sweet-keyboard.desktop" \
        "${PREFIX}/share/applications/sweet-keyboard-settings.desktop"
    rm -rf "${PREFIX}/share/sweet-keyboard"
    if [ "$(id -u)" -eq 0 ] && [ "$INSTALL_UDEV" -eq 1 ]; then
        rm -f /etc/udev/rules.d/99-sweet-keyboard-uinput.rules
    fi
    echo "Sweet Keyboard uninstalled from ${PREFIX}."
    exit 0
fi

mkdir -p \
    "${PREFIX}/bin" \
    "${PREFIX}/share/applications" \
    "${PREFIX}/share/sweet-keyboard"

install -Dm644 "$SCRIPT_DIR/files/share/applications/sweet-keyboard.desktop" \
    "${PREFIX}/share/applications/sweet-keyboard.desktop"
install -Dm644 "$SCRIPT_DIR/files/share/applications/sweet-keyboard-settings.desktop" \
    "${PREFIX}/share/applications/sweet-keyboard-settings.desktop"
install -Dm644 "$SCRIPT_DIR/files/share/sweet-keyboard/config.example.toml" \
    "${PREFIX}/share/sweet-keyboard/config.example.toml"
install -Dm644 "$SCRIPT_DIR/files/share/sweet-keyboard/sweet-keyboard.service" \
    "${PREFIX}/share/sweet-keyboard/sweet-keyboard.service"
install -Dm644 "$SCRIPT_DIR/files/share/sweet-keyboard/99-sweet-keyboard-uinput.rules" \
    "${PREFIX}/share/sweet-keyboard/99-sweet-keyboard-uinput.rules"
install -Dm644 "$SCRIPT_DIR/files/share/sweet-keyboard/LICENSE" \
    "${PREFIX}/share/sweet-keyboard/LICENSE"

if [ "$(id -u)" -eq 0 ] && [ "$INSTALL_UDEV" -eq 1 ]; then
    install -Dm644 "$SCRIPT_DIR/files/share/sweet-keyboard/99-sweet-keyboard-uinput.rules" \
        /etc/udev/rules.d/99-sweet-keyboard-uinput.rules
    if command -v udevadm >/dev/null 2>&1; then
        udevadm control --reload-rules 2>/dev/null || true
        udevadm trigger /dev/uinput 2>/dev/null || true
    fi
fi

# Record installation prefix atomically so sweet-keyboard-settings can update in-place.
conf_tmp="$(mktemp "${PREFIX}/share/sweet-keyboard/.install.conf.XXXXXX")"
printf 'PREFIX=%s\n' "$PREFIX" > "$conf_tmp"
chmod 644 "$conf_tmp"
mv -f "$conf_tmp" "${PREFIX}/share/sweet-keyboard/install.conf"

# Stage both binaries in the destination directory first, then atomically swap
# them into place so a disk-full error cannot leave a broken installation.
bin_dir="${PREFIX}/bin"
tmp_osk="$(mktemp "${bin_dir}/.sweet-keyboard.new.XXXXXX")"
tmp_settings="$(mktemp "${bin_dir}/.sweet-keyboard-settings.new.XXXXXX")"
cleanup_staged() {
    rm -f "$tmp_osk" "$tmp_settings"
}
trap cleanup_staged EXIT
cp "$SCRIPT_DIR/files/bin/sweet-keyboard" "$tmp_osk"
chmod 755 "$tmp_osk"
cp "$SCRIPT_DIR/files/bin/sweet-keyboard-settings" "$tmp_settings"
chmod 755 "$tmp_settings"

bak_osk=""
if [ -e "${bin_dir}/sweet-keyboard" ]; then
    bak_osk="$(mktemp "${bin_dir}/.sweet-keyboard.bak.XXXXXX")"
    cp -p "${bin_dir}/sweet-keyboard" "$bak_osk"
fi
mv -f "$tmp_osk" "${bin_dir}/sweet-keyboard"
if ! mv -f "$tmp_settings" "${bin_dir}/sweet-keyboard-settings"; then
    if [ -n "$bak_osk" ] && [ -e "$bak_osk" ]; then
        mv -f "$bak_osk" "${bin_dir}/sweet-keyboard" || true
    fi
    exit 1
fi
rm -f "$bak_osk"
trap - EXIT

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${PREFIX}/share/applications" 2>/dev/null || true
fi

echo "Sweet Keyboard installed to ${PREFIX}."
if [ "$(id -u)" -ne 0 ]; then
    echo "Make sure ${PREFIX}/bin is on your PATH."
    if [ ! -e /etc/udev/rules.d/99-sweet-keyboard-uinput.rules ]; then
        echo "Optional (for dialog-free Ctrl/Shift shortcuts on KDE/GNOME):"
        echo "  sudo install -Dm644 '${PREFIX}/share/sweet-keyboard/99-sweet-keyboard-uinput.rules' /etc/udev/rules.d/99-sweet-keyboard-uinput.rules"
        echo "  sudo udevadm control --reload-rules && sudo udevadm trigger /dev/uinput"
    fi
fi
EOF
chmod +x "$PKG_ROOT/install.sh"

tar -C "$STAGE_DIR" --owner=0 --group=0 --numeric-owner \
    -czf "$OUT" "$(basename "$PKG_ROOT")"
ls -lh "$OUT"
