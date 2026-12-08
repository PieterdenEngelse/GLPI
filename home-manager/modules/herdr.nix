# Herdr terminal multiplexer. Not in the Home Manager 26.05 channel and not
# in the NixOS 26.05 nixpkgs channel, so it's pulled directly from upstream's
# flake. Pinned by release tag, not branch -- bump deliberately when upgrading.
#
# Mutable settings are not managed here: Herdr's settings UI writes back to
# ~/.config/herdr/config.toml, and this leaves that file alone so the UI keeps
# working. The Home Manager module (programs.herdr) would replace it with a
# read-only store symlink and silently drop UI changes -- and it isn't
# available on release-26.05 anyway.
{ pkgs, ... }:

{
  home.packages = [
    (builtins.getFlake "github:herdrdev/herdr/v0.9.3").packages.${pkgs.system}.default

    # Required by `herdr integration install claude`, which writes
    # ~/.claude/hooks/herdr-agent-state.sh -- a python3 heredoc gated on
    # `command -v python3 >/dev/null 2>&1 || exit 0`. With no python3 on PATH
    # the hook exits 0 silently on every SessionStart, Herdr never learns the
    # Claude session id, and session restore just never happens -- while
    # `herdr integration status` still reports the hook as "current", because
    # that only checks the file exists. Stdlib only (json, os, random, socket,
    # time), so the interpreter alone is enough.
    pkgs.python3
  ];
}
