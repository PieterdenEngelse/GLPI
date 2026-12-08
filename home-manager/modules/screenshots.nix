{ config, lib, pkgs, ... }:

# Screenshot keybindings, the region-capture wrapper they call, and the logout
# icon -- grouped because all three are about the keyboard-shortcut and
# hicolor-icon plumbing rather than the panel.

let
  # The yellow logout icon, rasterised at build time from one SVG rather than
  # checked in as eight PNGs. Sized files are used, not the SVG itself: there
  # is no gdk-pixbuf loaders.cache in this system profile, so nothing here is
  # guaranteed to be able to rasterise SVG at runtime, and GTK would silently
  # fall back to xfce4-session's grey icon.
  logoutIcons = pkgs.runCommand "xfsm-logout-yellow" { nativeBuildInputs = [ pkgs.librsvg ]; } ''
    for s in 16 22 24 32 48 64 96 128; do
      mkdir -p "$out/''${s}x''${s}/actions"
      rsvg-convert -w "$s" -h "$s" \
        -o "$out/''${s}x''${s}/actions/xfsm-logout.png" ${../files/xfsm-logout.svg}
    done
  '';
in
{
  xfconf.settings.xfce4-keyboard-shortcuts = {
    # Required, or the custom bindings below are ignored in favour of defaults.
    "commands/custom/override" = true;

    # The key labelled PrtScrn on this laptop emits keycode 95 = F11, never
    # Print. Verified with `xinput test-xi2 --root`: a physical Shift+PrtScrn
    # logs Shift_L + 95. So the bindings that actually fire are the F11 ones;
    # the Print ones are kept for a real Print key (Fn, or an Fn-lock flip).
    "commands/custom/<Shift>F11" = "${config.home.homeDirectory}/.local/bin/screenshot-region";
    "commands/custom/<Primary><Shift>F11" =
      "xfce4-screenshooter -r -s ${config.home.homeDirectory}/Pictures/Screenshots";
    "commands/custom/<Shift>Print" = "${config.home.homeDirectory}/.local/bin/screenshot-region";
    "commands/custom/<Primary><Shift>Print" =
      "xfce4-screenshooter -r -s ${config.home.homeDirectory}/Pictures/Screenshots";
    "commands/custom/Print" = "xfce4-screenshooter";
    "commands/custom/<Alt>Print" = "xfce4-screenshooter -w";
  };

  # Region screenshot -> clipboard, with a notification. See the script's own
  # header for why a wrapper is needed at all.
  home.file.".local/bin/screenshot-region" = {
    source = ../files/screenshot-region;
    executable = true;
  };

  # Icons go in the data dir. hicolor needs an index.theme or the whole theme
  # directory is ignored and Icon= lookups silently fail -- that is exactly
  # what made the logout button appear blank before.
  xdg.dataFile = {
    "icons/hicolor/index.theme".source =
      "${pkgs.hicolor-icon-theme}/share/icons/hicolor/index.theme";
  } // lib.listToAttrs (map
    (s: lib.nameValuePair "icons/hicolor/${s}x${s}/actions/xfsm-logout.png" {
      source = "${logoutIcons}/${s}x${s}/actions/xfsm-logout.png";
    })
    [ "16" "22" "24" "32" "48" "64" "96" "128" ]);
}
