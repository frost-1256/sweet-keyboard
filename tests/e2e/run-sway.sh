#!/bin/sh
# End-to-end check of sweet-keyboard: a private D-Bus session with a
# headless sway, fcitx5 with Sweet IME or Mozc, foot as the text field and
# the keyboard. Types かんじ by tapping keys through a virtual pointer,
# picks the first candidate, saves screenshots and checks what foot
# received.
#
#   tests/e2e/run-sway.sh OUT_DIR
#
# E2E_IM picks the engine: sweetime (default) or mozc.
# - sweetime: set SWEET_IME_PACKAGE to a Sweet IME build (lib/fcitx5/
#   sweetime.so and share/, with io.github.sweetime.Keyboard1) and
#   SWEET_IME_DICT to its system.dict.
# - mozc: needs fcitx5-mozc installed.
# E2E_SCENARIO picks the taps: kanji (default; かんじ → 感じ) or pc (the
# PC layout: Ctrl+A, x, Tab and Shift+Left, which cat writes as ^A, x,
# a tab and ESC [1;2D).
# E2E_EXPECT is the text foot must receive (default per scenario).
# Build first:
#   cargo build --release -p sweet-keyboard --bin sweet-keyboard --example vtap
# Needs fcitx5 (5.1+, with the virtualkeyboard add-on), sway, foot, grim,
# dbus-run-session and the Noto Sans CJK fonts.
set -u
out=$(readlink -f "${1:?usage: run-sway.sh OUT_DIR}")
im=${E2E_IM:-sweetime}
scenario=${E2E_SCENARIO:-kanji}
if [ "$scenario" = pc ]; then
    expect=${E2E_EXPECT:-$(printf '\001x\t\033[1;2D')}
else
    expect=${E2E_EXPECT:-感じ}
fi
bin=$(readlink -f "${CARGO_TARGET_DIR:-$(dirname "$0")/../../target}/release")
pkg=
if [ "$im" = sweetime ]; then
    pkg=$(readlink -f "${SWEET_IME_PACKAGE:?set SWEET_IME_PACKAGE to a Sweet IME build}")
    : "${SWEET_IME_DICT:?set SWEET_IME_DICT to Sweet IME's system.dict}"
    export SWEET_IME_DICT
fi
rm -rf "$out"; mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/config/fcitx5" "$tmp/data" "$tmp/run" "$tmp/config/sway" "$tmp/home"
chmod 700 "$tmp/run"
cat > "$tmp/config/fcitx5/profile" <<PROFILE
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=$im

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=$im
Layout=

[GroupOrder]
0=Default
PROFILE
cat > "$tmp/config/sway/config" <<SWAY
output HEADLESS-1 resolution 1024x768
default_border none
SWAY

# Mozc keeps its user data under $HOME/.mozc.
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_RUNTIME_DIR="$tmp/run"
export SWEET_NO_UPDATE_CHECK=1 SWEET_KEYBOARD_DEBUG=1
if [ -n "$pkg" ]; then
    export FCITX_ADDON_DIRS="$pkg/lib/fcitx5${FCITX_ADDON_DIRS:+:$FCITX_ADDON_DIRS}:/usr/lib/x86_64-linux-gnu/fcitx5"
    export XDG_DATA_DIRS="$pkg/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
fi
unset WAYLAND_DISPLAY DISPLAY

# Mozc pages its candidates: also tap the next-page button (x=962) and the
# previous-page button (x=926), left of the hide button.
paging=
if [ "$im" = mozc ]; then
    paging='962,506 sleep:300 run:grim\ $out/4b-next-page.png 926,506 sleep:300'
fi

# The taps (vtap steps; $out expands in the session). 1024x768: the phone
# layout is 284 dp tall, its 44 dp candidate bar starts at y=484 and the
# key rows (58 dp) at y=532; ten keys are 102.4 dp wide. The first input
# method is keyboard-us, so the keyboard starts in English.
case $scenario in
kanji)
    # The globe key (x=307) switches to the Japanese engine. Then k a n j i,
    # Space (convert), Space (candidate list), the page buttons for Mozc,
    # the first candidate, and Enter twice (the second sends the newline
    # foot hands to cat).
    steps='run:grim\ $out/1-start.png
        307,735 sleep:500 run:grim\ $out/2-japanese.png
        768,619 51,619 717,677 666,619 768,561 run:grim\ $out/3-kanji.png
        461,735 sleep:300 run:grim\ $out/4a-converted.png
        461,735 sleep:500 run:grim\ $out/4-candidates.png
        '"$paging"'
        40,506 sleep:300 run:grim\ $out/5-picked.png
        947,735 947,735 sleep:500 run:grim\ $out/6-done.png'
    ;;
pc)
    # The layout switch in the toolbar (x=66) opens the PC layout: 299 dp
    # tall, bar at y=469, five 49.3 dp rows from y=517, keys 1024/15 dp
    # wide. Then Ctrl a (^A), x, Tab, Shift ← (ESC [1;2D) and Enter.
    steps='run:grim\ $out/1-start.png
        66,506 sleep:500 run:grim\ $out/2-pc.png
        43,739 sleep:300 run:grim\ $out/3-ctrl.png
        154,640 239,690 51,591
        68,690 853,739
        947,640 sleep:500 run:grim\ $out/4-done.png'
    ;;
*)
    echo "unknown E2E_SCENARIO $scenario" >&2
    exit 2
    ;;
esac
# One line, so the session can `eval "set -- $steps"`.
steps=$(printf '%s' "$steps" | tr '\n' ' ')

dbus-run-session -- sh -c '
    out=$1; tmp=$2; bin=$3; steps=$4
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
        sway -c "$tmp/config/sway/config" >"$out/sway.log" 2>&1 &
    sway_pid=$!
    for i in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/wayland-1" ] && break; sleep 0.2; done
    export WAYLAND_DISPLAY=wayland-1
    fcitx5 >"$out/fcitx5.log" 2>&1 &
    fcitx_pid=$!
    sleep 2
    foot -o "main.font=Noto Sans Mono CJK JP:size=14" sh -c "cat > $out/typed.txt" >"$out/foot.log" 2>&1 &
    foot_pid=$!
    sleep 2
    "$bin/sweet-keyboard" --show >"$out/osk.log" 2>&1 &
    osk_pid=$!
    sleep 2
    eval "set -- $steps"
    "$bin/examples/vtap" 1024 768 "$@" >"$out/vtap.log" 2>&1
    kill "$osk_pid" "$foot_pid" "$fcitx_pid" "$sway_pid" 2>/dev/null || true
    pkill -x mozc_server 2>/dev/null || true
    wait 2>/dev/null || true
' sh "$out" "$tmp" "$bin" "$steps"

echo "typed: $(cat "$out/typed.txt" 2>/dev/null | head -1)"
if grep -qF "$expect" "$out/typed.txt" 2>/dev/null; then
    echo PASSED
else
    echo "FAILED; logs in $out"
    tail -20 "$out/osk.log"
    exit 1
fi
