#!/usr/bin/env bash
# Start a headless GNOME or KDE Plasma desktop for the side-by-side pictures
# (item 390), as Ubuntu 24.04 and Kubuntu 24.04 ship them.
#
#   tests/visual/desktops/desktop.sh gnome|kde [scale]
#
# gnome: GNOME Shell 46 as a nested Wayland compositor (with Xwayland, as
#        the Ubuntu session has) inside Xvfb :50, Yaru theme and icons,
#        Ubuntu 11 font, Ubuntu's button layout.
# kde:   KWin (X11) + plasmashell 5.27 on Xvfb :60, Breeze, Noto Sans 10.
# scale: 1 (default) or 2. GNOME: the monitor scale; KDE: Xft.dpi 192 and
#        Plasma's QT_SCREEN_SCALE_FACTORS, as System Settings > Display does.
#
# Run it as an ordinary user (GNOME warns about root sessions in a banner).
# It writes $RUNTIME/env, which drive.py sources for the clients, and stays
# in the foreground until killed.
#
# Needs (Ubuntu 24.04): xvfb gnome-shell gnome-session xwayland
# xdg-desktop-portal xdg-desktop-portal-gnome xdg-desktop-portal-gtk
# qt6-gtk-platformtheme qt6-wayland yaru-theme-gtk yaru-theme-icon
# fonts-ubuntu kwin-x11 plasma-desktop plasma-workspace plasma-integration
# xdg-desktop-portal-kde breeze breeze-icon-theme fonts-noto-core
# libkf5globalaccel-bin dbus-x11 xdotool imagemagick tesseract-ocr
# wl-clipboard xclip. GNOME Shell also needs a system bus (dbus-daemon
# --system) and no /run/systemd/seats, or it asks logind, which a container
# does not run (docs/visual/linux-desktops.md).
set -euo pipefail

DESKTOP="${1:?usage: desktop.sh gnome|kde [scale]}"
SCALE="${2:-1}"
WIDTH="${WIDTH:-1920}"
HEIGHT="${HEIGHT:-1200}"
case "$DESKTOP" in
    gnome) NUMBER=50 ;;
    kde) NUMBER=60 ;;
    *) echo "gnome or kde" >&2; exit 2 ;;
esac
# Always this folder (run.sh and drive.py look for it there), so the rm
# below can never reach a folder the caller named.
RUNTIME="/tmp/caspar-desktop-$DESKTOP-$(id -u)"
rm -rf "$RUNTIME"
mkdir -p "$RUNTIME"
chmod 700 "$RUNTIME"
export XDG_RUNTIME_DIR="$RUNTIME"
export XDG_CONFIG_HOME="$RUNTIME/config" XDG_DATA_HOME="$RUNTIME/data" XDG_CACHE_HOME="$RUNTIME/cache"
mkdir -p "$XDG_CONFIG_HOME"

DPI=$((96 * SCALE))
rm -f "/tmp/.X$NUMBER-lock"
if [[ "$DESKTOP" == gnome ]]; then
    # The nested compositor draws into one Xvfb window of the monitor's size.
    Xvfb ":$NUMBER" -screen 0 "$((WIDTH * SCALE))x$((HEIGHT * SCALE))x24" -dpi 96 > "$RUNTIME/xvfb.log" 2>&1 &
else
    Xvfb ":$NUMBER" -screen 0 "$((WIDTH * SCALE))x$((HEIGHT * SCALE))x24" -dpi "$DPI" > "$RUNTIME/xvfb.log" 2>&1 &
fi
XVFB=$!
trap 'kill $XVFB 2> /dev/null || true' EXIT
for _ in $(seq 50); do [[ -e "/tmp/.X11-unix/X$NUMBER" ]] && break; sleep 0.1; done
export DISPLAY=":$NUMBER"

if [[ "$DESKTOP" == gnome ]]; then
    # Ubuntu's session values (/usr/share/xsessions/ubuntu.desktop, gdm).
    export XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_DESKTOP=ubuntu XDG_SESSION_TYPE=wayland
    export DESKTOP_SESSION=ubuntu GNOME_SHELL_SESSION_MODE=ubuntu
    cat > "$RUNTIME/session.sh" <<INNER
set -e
gsettings set org.gnome.desktop.interface gtk-theme Yaru
gsettings set org.gnome.desktop.interface icon-theme Yaru
gsettings set org.gnome.desktop.interface font-name 'Ubuntu 11'
gsettings set org.gnome.desktop.interface monospace-font-name 'Ubuntu Mono 13'
gsettings set org.gnome.desktop.wm.preferences button-layout ':minimize,maximize,close'
gsettings set org.gnome.desktop.notifications show-banners false
gsettings set org.gnome.mutter center-new-windows true
gsettings set org.gnome.desktop.interface enable-animations false
echo "export DBUS_SESSION_BUS_ADDRESS='\$DBUS_SESSION_BUS_ADDRESS'" > "$RUNTIME/env.bus"
MUTTER_DEBUG_DUMMY_MODE_SPECS=$((WIDTH * SCALE))x$((HEIGHT * SCALE)) MUTTER_DEBUG_DUMMY_MONITOR_SCALES=$SCALE \
    exec gnome-shell --nested --wayland > "$RUNTIME/shell.log" 2>&1
INNER
    {
        echo "export XDG_RUNTIME_DIR='$RUNTIME' WAYLAND_DISPLAY=wayland-0"
        echo "export XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_DESKTOP=ubuntu XDG_SESSION_TYPE=wayland DESKTOP_SESSION=ubuntu GNOME_SHELL_SESSION_MODE=ubuntu"
        echo "export XDG_CONFIG_HOME='$XDG_CONFIG_HOME' XDG_DATA_HOME='$XDG_DATA_HOME' XDG_CACHE_HOME='$XDG_CACHE_HOME'"
        echo "export OUTER_DISPLAY=:$NUMBER"
    } > "$RUNTIME/env"
else
    export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=KDE XDG_SESSION_TYPE=x11 DESKTOP_SESSION=plasma
    export KDE_FULL_SESSION=true KDE_SESSION_VERSION=5 KDE_APPLICATIONS_AS_SCOPE=1
    # startplasma-x11 sets these from kcmfonts/kscreen; done by hand here.
    cat > "$XDG_CONFIG_HOME/kdeglobals" <<INNER
[General]
font=Noto Sans,10,-1,5,50,0,0,0,0,0
menuFont=Noto Sans,10,-1,5,50,0,0,0,0,0
toolBarFont=Noto Sans,10,-1,5,50,0,0,0,0,0
smallestReadableFont=Noto Sans,8,-1,5,50,0,0,0,0,0
fixed=Hack,10,-1,5,50,0,0,0,0,0
[Icons]
Theme=breeze
[KDE]
LookAndFeelPackage=org.kde.breeze.desktop
widgetStyle=Breeze
INNER
    # System Settings > Display at 200 % writes these; Plasma's startup
    # (krdb) then puts Xft.dpi in the X resources, which winit reads.
    if [[ "$SCALE" != 1 ]]; then
        printf '[KScreen]\nScaleFactor=%s\nScreenScaleFactors=screen=%s;\n' "$SCALE" "$SCALE" >> "$XDG_CONFIG_HOME/kdeglobals"
        printf '[General]\nforceFontDPI=%s\n' "$DPI" > "$XDG_CONFIG_HOME/kcmfonts"
    fi
    QT_SCREEN_SCALE_FACTORS=""
    [[ "$SCALE" != 1 ]] && QT_SCREEN_SCALE_FACTORS="screen=$SCALE;"
    cat > "$RUNTIME/session.sh" <<INNER
echo "export DBUS_SESSION_BUS_ADDRESS='\$DBUS_SESSION_BUS_ADDRESS'" > "$RUNTIME/env.bus"
kwin_x11 > "$RUNTIME/kwin.log" 2>&1 &
sleep 2
plasmashell > "$RUNTIME/shell.log" 2>&1 &
# krdb's part of startplasma, which is not run here: the font DPI.
sleep 5
echo "Xft.dpi: $DPI" | xrdb -merge
wait
INNER
    {
        echo "export XDG_RUNTIME_DIR='$RUNTIME' DISPLAY=:$NUMBER OUTER_DISPLAY=:$NUMBER"
        echo "export XDG_CURRENT_DESKTOP=KDE XDG_SESSION_DESKTOP=KDE XDG_SESSION_TYPE=x11 DESKTOP_SESSION=plasma KDE_FULL_SESSION=true KDE_SESSION_VERSION=5"
        echo "export XDG_CONFIG_HOME='$XDG_CONFIG_HOME' XDG_DATA_HOME='$XDG_DATA_HOME' XDG_CACHE_HOME='$XDG_CACHE_HOME'"
        echo "export QT_AUTO_SCREEN_SCALE_FACTOR=0 QT_SCREEN_SCALE_FACTORS='$QT_SCREEN_SCALE_FACTORS'"
    } > "$RUNTIME/env"
fi
echo "$DESKTOP desktop on :$NUMBER, env in $RUNTIME/env"
dbus-run-session -- bash "$RUNTIME/session.sh"
