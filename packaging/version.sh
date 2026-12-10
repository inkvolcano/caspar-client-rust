# Sourced by the packaging scripts. Splits the release version (the tag, e.g.
# v2.3.1-321 or 2.3.1) into the pieces each package format wants:
#
#   VERSION        as given, minus a leading "v"           2.3.1-321
#   SHORT_VERSION  the three numbers                       2.3.1
#   BUILD_NUMBER   the build after the dash, if any        321
#
# Fails on anything that does not start with three dotted numbers, so a
# mistyped tag stops the release instead of producing a package the updater
# cannot order.
parse_version() {
    VERSION="${1#v}"
    SHORT_VERSION="$(printf '%s' "$VERSION" | sed -n 's/^\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\).*/\1/p')"
    if [ -z "$SHORT_VERSION" ]; then
        echo "version '$1' does not start with MAJOR.MINOR.REVISION" >&2
        return 1
    fi
    case "$VERSION" in
        *[!A-Za-z0-9.+~-]*)
            echo "version '$1' has characters a package version cannot carry" >&2
            return 1 ;;
    esac
    BUILD_NUMBER="$(printf '%s' "$VERSION" | sed -n 's/^[0-9.]*-\([0-9][0-9]*\).*/\1/p')"
}
