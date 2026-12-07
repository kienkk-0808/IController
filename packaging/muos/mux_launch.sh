#!/bin/sh
# muOS Application Launcher for IController

if [ -f /opt/muos/script/var/func.sh ]; then
    . /opt/muos/script/var/func.sh
fi

APP_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$APP_DIR" || exit 1

MOTO_PATH="/sys/class/power_supply/axp2202-battery/moto"
BACKLIGHT_PATH=""
ORIG_BRIGHTNESS=""

for b in /sys/class/backlight/*/brightness; do
    if [ -f "$b" ]; then
        BACKLIGHT_PATH="$b"
        ORIG_BRIGHTNESS="$(cat "$b" 2>/dev/null)"
        break
    fi
done

cleanup() {
    # Failsafe: always stop rumble motor and restore screen brightness on exit
    if [ -f "$MOTO_PATH" ]; then
        echo 0 > "$MOTO_PATH" 2>/dev/null
    fi
    if [ -n "$BACKLIGHT_PATH" ] && [ -n "$ORIG_BRIGHTNESS" ]; then
        echo "$ORIG_BRIGHTNESS" > "$BACKLIGHT_PATH" 2>/dev/null
    fi
}

trap cleanup EXIT INT TERM

chmod +x "$APP_DIR/bin/ic-handheld" 2>/dev/null
"$APP_DIR/bin/ic-handheld" > "$APP_DIR/ic-handheld.log" 2>&1
