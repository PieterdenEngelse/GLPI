#!/bin/sh
# deb: configure [old-version]   rpm: 1 = install, 2+ = upgrade   arch: post_install
set -e
#COMMON#
upgrade=no
case "${1:-}" in
    configure) [ -n "${2:-}" ] && upgrade=yes ;;
    '' | *[!0-9]*) ;;      # not rpm's count: pacman passes a version here
    0 | 1) ;;
    *) upgrade=yes ;;      # rpm: 2 or more installed instances
esac
if [ "$upgrade" = yes ]; then
    glpi_inv_after_upgrade
else
    glpi_inv_fix_perms
    if glpi_inv_systemd; then systemctl daemon-reload || true; fi
    glpi_inv_next_steps
fi
