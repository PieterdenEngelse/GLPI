#!/bin/sh
# deb: remove | purge | upgrade ...   rpm: 0 / 1   arch: post_remove
set -e
#COMMON#
if glpi_inv_systemd; then systemctl daemon-reload || true; fi
case "${1:-}" in
    purge)
        rm -rf /etc/glpi-inv
        echo "glpi-inv: /etc/glpi-inv removed. Its MariaDB schema is never dropped by a package;"
        echo "          if you want it gone: DROP DATABASE glpi_inv;"
        ;;
esac
