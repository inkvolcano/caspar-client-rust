#!/usr/bin/env bash
# Check that every oracle program built under DIR... loads Qt from QT_ROOT_DIR.
#
#   QT_ROOT_DIR=/path/to/Qt/6.5.3/gcc_64 tools/ci/check-qt-linkage.sh oracle target/oracle
#
# Prints one line per program that links Qt and exits 1 if any loads a Qt
# library from elsewhere (or one ldd cannot find).
set -uo pipefail
QT="${QT_ROOT_DIR:?set QT_ROOT_DIR}"
[ $# -gt 0 ] || set -- oracle
bad=0 seen=0
while IFS= read -r -d '' f; do
    head -c4 "$f" 2>/dev/null | grep -q $'\x7fELF' || continue
    libs="$(ldd "$f" 2>/dev/null | grep -E 'libQt6[A-Za-z0-9]*\.so')" || continue
    seen=$((seen + 1))
    wrong="$(grep -v "=> $QT/lib/" <<<"$libs")"
    if [ -n "$wrong" ]; then
        bad=1
        echo "WRONG QT $f"
        sed 's/^/    /' <<<"$wrong"
    else
        echo "ok       $f"
    fi
done < <(find "$@" -type f -perm -u+x -print0 2>/dev/null)
echo "$seen programs link Qt"
[ "$seen" -gt 0 ] || { echo "no oracle program linking Qt was found" >&2; exit 1; }
exit $bad
