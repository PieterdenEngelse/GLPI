# Written by glpi-inv. Do not hand-edit: this file is rewritten whole.
#
# Session expiry for the GLPI pool, changed from the dashboard.
# Importing this file is what makes these real, and
# `nixos-rebuild switch` is what applies them - the app cannot,
# because php.ini is a read-only store path and PHP has no runtime
# settings interface.
#
# phpOptions is types.lines, so this merges with the pool's own
# definition in glpi.nix instead of conflicting with it. But a key
# that glpi.nix's `php.buildEnv { extraConfig }` ALSO sets is loaded
# after this one and wins, so only keys absent from there appear
# here.
{ ... }:
{
  # Nothing is set from the dashboard.
}
