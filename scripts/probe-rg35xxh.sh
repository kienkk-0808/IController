#!/bin/sh
# Phase 0 Hardware Probe Script for Anbernic RG35XX H (muOS)
# Run via SSH: sh probe-rg35xxh.sh > hardware_report.txt

echo "=== SYSTEM ==="
uname -a
cat /opt/muos/config/version.txt 2>/dev/null || echo "version.txt not found"

echo ""
echo "=== INPUT DEVICES ==="
cat /proc/bus/input/devices

echo ""
echo "=== BATTERY & POWER SUPPLY ==="
ls -la /sys/class/power_supply/ 2>/dev/null || true
ls -la /sys/class/power_supply/axp2202-battery/ 2>/dev/null || true
cat /sys/class/power_supply/axp2202-battery/capacity 2>/dev/null || true

echo ""
echo "=== RUMBLE / MOTOR NODES ==="
find /sys/class/ -iname "*moto*" -o -iname "*vibr*" -o -iname "*rumble*" 2>/dev/null

echo ""
echo "=== BACKLIGHT NODES ==="
ls -la /sys/class/backlight/ 2>/dev/null || true
for b in /sys/class/backlight/*; do
    if [ -d "$b" ]; then
        echo "Backlight: $b"
        echo "  brightness: $(cat "$b/brightness" 2>/dev/null)"
        echo "  max_brightness: $(cat "$b/max_brightness" 2>/dev/null)"
    fi
done

echo ""
echo "=== TEST MOTOR PULSE (0.2s) ==="
MOTO="/sys/class/power_supply/axp2202-battery/moto"
if [ -f "$MOTO" ]; then
    echo "Testing $MOTO..."
    echo 1 > "$MOTO"
    sleep 0.2
    echo 0 > "$MOTO"
    echo "Done. Did it vibrate?"
else
    echo "$MOTO not found."
fi

echo ""
echo "=== NEXT STEP ==="
echo "Run 'evtest /dev/input/eventX' manually to record exact BTN_* and ABS_* codes."
