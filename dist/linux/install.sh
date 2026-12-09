#!/bin/sh
# glpi-inv installer for any Linux, from the release tarball (installer plan 4.4).
#
#   sudo ./install.sh --system       /usr/bin, /etc/glpi-inv, a system service
#   ./install.sh --user              ~/.local/lib/glpi-inv, a user service, no root
#   ./install.sh --system --destdir DIR
#                                    stage into DIR for a package (PKGBUILD);
#                                    no user, no systemctl, no manifest
#   [sudo] ./install.sh --system|--user --uninstall
#
# Which files go where is NOT written here: install-files.sh is generated from
# dist/files.toml by tools/dist-gen, the same list the .deb/.rpm/.msi use.
#
# Every file is copied beside its target and renamed over it, never written in
# place: a running binary cannot be overwritten (ETXTBSY), and a rename is
# atomic. The env file is the admin's: installed only when absent, and left
# behind by --uninstall. Everything else installed is recorded in a manifest,
# and --uninstall removes exactly that.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
mode="" uninstall=no destdir=""
while [ $# -gt 0 ]; do
    case "$1" in
        --system) mode=system ;;
        --user) mode=user ;;
        --uninstall) uninstall=yes ;;
        --destdir) destdir=${2:?--destdir needs a directory}; shift ;;
        -h | --help) sed -n '2,10p' "$0"; exit 0 ;;
        *) echo "install.sh: unknown argument: $1" >&2; exit 2 ;;
    esac
    shift
done
[ -n "$mode" ] || { echo "install.sh: say --system or --user (see --help)" >&2; exit 2; }
[ "$mode" = system ] && [ -z "$destdir" ] && [ "$(id -u)" != 0 ] &&
    { echo "install.sh: --system needs root (sudo ./install.sh --system)" >&2; exit 1; }

. "$here/common.sh"
. "$here/install-files.sh"

if [ "$mode" = system ]; then
    manifest=/var/lib/glpi-inv/install-manifest
    sysctl() { systemctl "$@"; }
    binary=/usr/bin/glpi-inv
else
    manifest=$HOME/.local/share/glpi-inv/install-manifest
    sysctl() { systemctl --user "$@"; }
    binary=$HOME/.local/lib/glpi-inv/glpi-inv
fi

# ------------------------------------------------------------------ uninstall
if [ "$uninstall" = yes ]; then
    [ -f "$manifest" ] || { echo "install.sh: nothing recorded at $manifest - was it installed with --$mode?" >&2; exit 1; }
    sysctl disable --now glpi-inv.service 2>/dev/null || true
    while IFS="$(printf '\t')" read -r kind path; do
        case "$kind" in
            file) rm -f "$path" ;;
            config) echo "kept: $path (your settings and credentials - remove it yourself)" ;;
        esac
    done <"$manifest"
    rm -f "$manifest"
    sysctl daemon-reload 2>/dev/null || true
    echo "glpi-inv uninstalled. Its MariaDB schema glpi_inv is never dropped by this script."
    exit 0
fi

# ------------------------------------------------------------------ install
upgrade=no
[ -z "$destdir" ] && [ -e "$binary" ] && upgrade=yes

if [ "$mode" = system ] && [ -z "$destdir" ]; then
    glpi_inv_ensure_user
    mkdir -p /var/lib/glpi-inv
fi
if [ -z "$destdir" ]; then
    mkdir -p "$(dirname "$manifest")"
    : >"$manifest.new"
fi

# put SRC DEST MODE GROUP CONFIG - called by files_system / files_user.
put() {
    src=$here/$1 dest=$destdir$2 fmode=$3 group=$4 config=$5
    if [ "$config" = 1 ] && [ -e "$dest" ]; then
        echo "kept: $dest (already there - not replaced)"
    else
        mkdir -p "$(dirname "$dest")"
        cp "$src" "$dest.glpi-inv-new"
        chmod "$fmode" "$dest.glpi-inv-new"
        if [ -n "$group" ] && [ -z "$destdir" ]; then chgrp "$group" "$dest.glpi-inv-new"; fi
        mv -f "$dest.glpi-inv-new" "$dest"
    fi
    if [ -z "$destdir" ]; then
        if [ "$config" = 1 ]; then k=config; else k=file; fi
        printf '%s\t%s\n' "$k" "$2" >>"$manifest.new"
    fi
}

if [ "$mode" = system ]; then files_system; else files_user; fi

[ -n "$destdir" ] && { echo "staged into $destdir"; exit 0; }
mv -f "$manifest.new" "$manifest"

if [ "$mode" = system ]; then
    if [ "$upgrade" = no ]; then glpi_inv_fix_perms; fi
    if glpi_inv_systemd; then systemctl daemon-reload; fi
    if [ "$upgrade" = yes ]; then glpi_inv_after_upgrade; else glpi_inv_next_steps; fi
else
    sysctl daemon-reload 2>/dev/null || true
    if [ "$upgrade" = yes ]; then
        sysctl try-restart glpi-inv.service 2>/dev/null || true
        "$binary" check-config || echo "glpi-inv: check-config reported a problem - see above."
    else
        cat <<MSG

glpi-inv is installed for $(id -un) and NOT started: it needs credentials first.
  1. Fill in ~/.config/glpi-inv/env (every key is explained in the file).
  2. Check it:   $binary check-config
  3. Start it:   systemctl --user enable --now glpi-inv
MSG
    fi
fi
