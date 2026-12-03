#!/bin/sh
# End-to-end check of sweet-keyboard with Sweet IME: a private D-Bus
# session with a headless sway, fcitx5 with the Sweet IME add-on, foot as
# the text field and the keyboard. Taps keys through a virtual pointer,
# saves screenshots and checks what foot received.
#
#   tests/e2e/run-sway.sh SWEET_IME_PACKAGE OUT_DIR
#
# SWEET_IME_PACKAGE holds lib/fcitx5/sweetime.so and share/ (a Sweet IME
# build with io.github.sweetime.Keyboard1). Set SWEET_IME_DICT to its
# system.dict. Build first:
#   cargo build --release -p sweet-keyboard --bin sweet-keyboard --example vtap
# Needs fcitx5 (5.1+, with the virtualkeyboard add-on), sway, foot, grim,
# dbus-run-session and the Noto Sans CJK fonts. Exits non-zero unless foot
# received 感じ.
set -u
pkg=$(readlink -f "${1:?usage: run-sway.sh SWEET_IME_PACKAGE OUT_DIR}")
out=$(readlink -f "${2:?usage: run-sway.sh SWEET_IME_PACKAGE OUT_DIR}")
bin=$(readlink -f "${CARGO_TARGET_DIR:-$(dirname "$0")/../../target}/release")
: "${SWEET_IME_DICT:?set SWEET_IME_DICT to Sweet IME's system.dict}"
rm -rf "$out"; mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/config/fcitx5" "$tmp/data" "$tmp/run" "$tmp/config/sway"
chmod 700 "$tmp/run"
cat > "$tmp/config/fcitx5/profile" <<PROFILE
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=sweetime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=sweetime
Layout=

[GroupOrder]
0=Default
PROFILE
cat > "$tmp/config/sway/config" <<SWAY
output HEADLESS-1 resolution 1024x768
default_border none
SWAY

export XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_RUNTIME_DIR="$tmp/run"
export SWEET_NO_UPDATE_CHECK=1 SWEET_KEYBOARD_DEBUG=1 SWEET_IME_DICT
export FCITX_ADDON_DIRS="$pkg/lib/fcitx5${FCITX_ADDON_DIRS:+:$FCITX_ADDON_DIRS}:/usr/lib/x86_64-linux-gnu/fcitx5"
export XDG_DATA_DIRS="$pkg/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
unset WAYLAND_DISPLAY DISPLAY

dbus-run-session -- sh -c '
    out=$1; tmp=$2; bin=$3
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
        sway -c "$tmp/config/sway/config" >"$out/sway.log" 2>&1 &
    for i in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/wayland-1" ] && break; sleep 0.2; done
    export WAYLAND_DISPLAY=wayland-1
    fcitx5 >"$out/fcitx5.log" 2>&1 &
    sleep 2
    foot -o "main.font=Noto Sans Mono CJK JP:size=14" sh -c "cat > $out/typed.txt" >"$out/foot.log" 2>&1 &
    sleep 2
    "$bin/sweet-keyboard" --show >"$out/osk.log" 2>&1 &
    sleep 2
    # 1024x768: the keyboard is 284 dp tall, its 44 dp candidate bar starts
    # at y=484 and the key rows (58 dp) at y=532; ten keys are 102.4 dp wide.
    # The first input method is keyboard-us, so the keyboard starts in
    # English: the globe key (x=307) switches to Sweet IME. Then
    # k a n j i, Space twice (candidate list), the first candidate, and
    # Enter twice (the second sends the newline foot hands to cat).
    "$bin/examples/vtap" 1024 768 \
        "run:grim $out/1-start.png" \
        307,735 sleep:500 "run:grim $out/2-japanese.png" \
        768,619 51,619 717,677 666,619 768,561 "run:grim $out/3-kanji.png" \
        461,735 461,735 sleep:500 "run:grim $out/4-candidates.png" \
        40,506 sleep:300 "run:grim $out/5-picked.png" \
        947,735 947,735 sleep:500 "run:grim $out/6-done.png" >"$out/vtap.log" 2>&1
    pkill -f "$bin/sweet-keyboard"; pkill foot; pkill fcitx5; pkill sway
    wait 2>/dev/null
' sh "$out" "$tmp" "$bin"

echo "typed: $(cat "$out/typed.txt" 2>/dev/null | head -1)"
if grep -q '感じ' "$out/typed.txt" 2>/dev/null; then
    echo PASSED
else
    echo "FAILED; logs in $out"
    tail -20 "$out/osk.log"
    exit 1
fi
