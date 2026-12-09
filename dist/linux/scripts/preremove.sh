#!/bin/sh
# deb: remove | upgrade | ...   rpm: 0 = remove, 1 = upgrade   arch: pre_remove (removal only)
set -e
#COMMON#
case "${1:-}" in
    upgrade | failed-upgrade | 1) exit 0 ;;
esac
if glpi_inv_systemd; then systemctl disable --now glpi-inv.service || true; fi
