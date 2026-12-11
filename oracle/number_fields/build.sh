#!/bin/sh
# Oracle for number fields under every locale (items 277, 278). Builds two
# small programs against Qt 6 and rewrites what the Rust side replays:
#   crates/qtcompat/src/locale_data.rs              every QLocale's number data
#   crates/qtcompat/tests/golden/locale.txt.gz      QLocale toInt/toDouble/toString
#   crates/caspar-widgets/tests/golden/spin/*.txt   real QSpinBox sessions per locale
# The spin boxes' ranges in the client itself come from the dialog oracles:
# oracle/settings_window/build.sh and oracle/inspector_window/build.sh write
# crates/caspar-ui/tests/golden/number_fields/{settings,inspector}.txt.
#
# Needs g++, pkg-config, qt6-base-dev and these locales generated
# (locale-gen): nl_NL de_DE fr_FR de_CH sv_SE ar_EG fa_IR en_US, all .UTF-8.
# Does not need the client sources. Debian's Qt 6.4.2 refuses a lowercase
# "e" exponent under sv_SE; crates/qtcompat/tests/locale.rs skips those.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build="$here/build"
mkdir -p "$build" "$root/crates/caspar-widgets/tests/golden/spin"
flags="-std=c++17 -fPIC -O1 -w"

g++ $flags $(pkg-config --cflags Qt6Core) "$here/locale_oracle.cpp" $(pkg-config --libs Qt6Core) \
    -o "$build/locale_oracle"
"$build/locale_oracle" table > "$build/locales.tsv"
python3 "$here/gen_table.py" "$build/locales.tsv" "$(pkg-config --modversion Qt6Core)" > "$root/crates/qtcompat/src/locale_data.rs"
python3 "$here/gen_locale_cases.py" 277 300 > "$here/locale_cases.txt"
"$build/locale_oracle" cases "$here/locale_cases.txt" | gzip -9n \
    > "$root/crates/qtcompat/tests/golden/locale.txt.gz"

g++ $flags $(pkg-config --cflags Qt6Widgets Qt6Test) "$here/spin_oracle.cpp" \
    $(pkg-config --libs Qt6Widgets Qt6Test) -o "$build/spin_oracle"
spin="$root/crates/caspar-widgets/tests/golden/spin"
python3 "$here/gen_spin_cases.py" "" 278 25 > "$spin/cases.txt"
for l in C nl_NL de_DE fr_FR de_CH sv_SE ar_EG fa_IR en_US; do
    case $l in C) lc=C ;; *) lc=$l.UTF-8 ;; esac
    LC_ALL=$lc QT_QPA_PLATFORM=offscreen "$build/spin_oracle" "$spin/cases.txt" > "$spin/$l.txt"
done
echo "wrote locale_data.rs, locale.txt.gz and spin/*.txt"
