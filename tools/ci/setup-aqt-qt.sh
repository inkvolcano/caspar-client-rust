#!/usr/bin/env bash
# Point the oracles at a Qt installed by aqtinstall instead of the distro's.
#
#   tools/ci/setup-aqt-qt.sh /path/to/Qt/6.5.3/gcc_64
#
# The oracle scripts find Qt through pkg-config (includedir, libexecdir,
# --cflags/--libs), link with bare -lQt6Core, and fall back to the Debian
# paths /usr/include/x86_64-linux-gnu/qt6, /usr/lib/qt6/{libexec,bin} and
# qmake6. This makes every one of those resolve to the given Qt, so a build
# cannot silently pick up another Qt. Refuses to run when a distro Qt 6 is
# installed. Writes the environment to $GITHUB_ENV when set, else prints it
# as export lines for eval.
set -euo pipefail

QT="$(cd "${1:?usage: tools/ci/setup-aqt-qt.sh /path/to/Qt/<version>/gcc_64}" && pwd)"
[ -f "$QT/lib/libQt6Core.so" ] || { echo "no lib/libQt6Core.so under $QT" >&2; exit 1; }

if dpkg-query -W -f='${Status}\n' libqt6core6 2>/dev/null | grep -q 'install ok installed' \
   || dpkg-query -W -f='${Status}\n' libqt6core6t64 2>/dev/null | grep -q 'install ok installed'; then
    echo "a distro Qt 6 is installed (libqt6core6): remove it, or the oracles may mix the two" >&2
    exit 1
fi

# Qt writes its own .pc files; aqtinstall rewrites their prefix. Do it again
# in case that step was skipped, so prefix always points at this install.
PC="$QT/lib/pkgconfig"
[ -f "$PC/Qt6Core.pc" ] || { echo "no $PC/Qt6Core.pc: this Qt has no pkg-config files" >&2; exit 1; }
sed -i "s|^prefix=.*|prefix=$QT|" "$PC"/*.pc

# The Debian fallback paths some scripts use.
SUDO=""; [ "$(id -u)" = 0 ] || SUDO=sudo
$SUDO mkdir -p /usr/lib/qt6 /usr/include/x86_64-linux-gnu
for pair in "$QT/libexec:/usr/lib/qt6/libexec" "$QT/bin:/usr/lib/qt6/bin" \
            "$QT/include:/usr/include/x86_64-linux-gnu/qt6" "$QT/bin/qmake:/usr/local/bin/qmake6"; do
    src="${pair%%:*}" dst="${pair#*:}"
    if [ -e "$dst" ] && [ ! -L "$dst" ]; then
        echo "$dst exists and is not a link: refusing to shadow it" >&2
        exit 1
    fi
    $SUDO ln -sfn "$src" "$dst"
done

env_lines=(
    "QT_ROOT_DIR=$QT"
    "PKG_CONFIG_PATH=$PC${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
    "LIBRARY_PATH=$QT/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
    "LD_LIBRARY_PATH=$QT/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    "PATH=$QT/bin:$PATH"
)
if [ -n "${GITHUB_ENV:-}" ]; then
    printf '%s\n' "${env_lines[@]}" >> "$GITHUB_ENV"
else
    printf 'export %q\n' "${env_lines[@]}"
fi

PKG_CONFIG_PATH="$PC" pkg-config --modversion Qt6Core >&2
