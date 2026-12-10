# Sourced by the packaging scripts after parse_version (packaging/version.sh).
# Sets NOTICES to the THIRD-PARTY-NOTICES.txt the package ships:
# $THIRD_PARTY_NOTICES when set (CI generates it once per job), otherwise one
# generated into <work-dir> now. Either way it must name this version, so a
# package never ships a stale file or none at all.
#
#   resolve_notices <work-dir>
resolve_notices() {
    if [ -n "${THIRD_PARTY_NOTICES:-}" ]; then
        NOTICES="$THIRD_PARTY_NOTICES"
        [ -f "$NOTICES" ] || { echo "THIRD_PARTY_NOTICES names $NOTICES, which does not exist" >&2; return 1; }
    else
        NOTICES="$1/THIRD-PARTY-NOTICES.txt"
        "$(dirname "${BASH_SOURCE[0]}")/generate.sh" "v$VERSION" "$NOTICES"
    fi
    if ! grep -qx "CasparCG Client v$VERSION" "$NOTICES"; then
        echo "$NOTICES is not for v$VERSION; regenerate it with packaging/notices/generate.sh" >&2
        return 1
    fi
}
