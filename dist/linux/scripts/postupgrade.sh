#!/bin/sh
# arch: post_upgrade (pacman calls this instead of post_install on upgrade)
set -e
#COMMON#
glpi_inv_after_upgrade
