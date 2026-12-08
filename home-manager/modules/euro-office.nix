{ lib, pkgs, ... }:

# Euro-Office: its panel launcher (plugin-20) and the file associations its
# own desktop file would otherwise hijack.

let
  # Installed system-wide via /etc/nixos/configuration.nix, so reference it
  # through the system profile rather than ~/euro-office-desktopeditors/result.
  # That build directory is disposable; this path is not.
  euroOffice = "/run/current-system/sw/bin/euro-office-desktopeditors";
  euroOfficeIcon =
    "/run/current-system/sw/share/icons/hicolor/48x48/apps/euro-office-euro-office.png";

  # The panel launcher's desktop file keeps the numeric name xfce4-panel gave
  # it. plugins/plugin-20/items refers to it by exactly this string, so the two
  # must not drift apart.
  launcherFile = "17910354900.desktop";

  # Installed as a writable *copy* by the activation block below rather than
  # linked in through home.file -- see that block for why. Deliberately
  # minimal: the app's own desktop file carries Actions=, a 2 KB MimeType list
  # and ~40 translated Name[xx] lines, and the launcher plugin did not launch
  # reliably from it.
  launcherDesktop = pkgs.writeText "euro-office-launcher.desktop" ''
    [Desktop Entry]
    Version=1.0
    Type=Application
    Name=Euro-Office
    Comment=Edit office documents
    Exec=${euroOffice}
    Icon=${euroOfficeIcon}
    Terminal=false
    StartupNotify=true
    Categories=Office;X-XFCE;X-Xfce-Toplevel;
  '';
in
{
  # The plugin type and its item list both matter: without the type key the
  # panel has no idea what plugin 20 is.
  xfconf.settings.xfce4-panel = {
    "plugins/plugin-20" = "launcher";
    "plugins/plugin-20/items" = [ launcherFile ];
  };

  # The launcher's desktop file has to be a writable regular file, not a
  # home.file symlink into /nix/store. xfce4-panel rewrites that file in place
  # whenever the launcher is saved -- opening its Properties dialog is enough.
  # Against a read-only store symlink it cannot, so instead of failing it
  # silently writes a fresh timestamped copy beside it and *appends* that copy
  # to plugins/plugin-20/items. A launcher holding more than one item is drawn
  # with an extra arrow button that pops the rest up as a menu, which is
  # exactly what showed up on 2026-10-04: two identical copies written two
  # seconds apart, with the original symlink dropped from the item list. A
  # plain 644 copy lets the panel rewrite in place, so it never duplicates.
  #
  # entryAfter "linkGeneration" is load-bearing. That is the stage which
  # removes the previous generation's symlink at this path, and it has to run
  # before the install below rather than after it.
  home.activation.euroOfficeLauncher =
    lib.hm.dag.entryAfter [ "linkGeneration" ] ''
      euroLauncherTarget="$HOME/.config/xfce4/panel/launcher-20/${launcherFile}"
      run mkdir -p "$(dirname "$euroLauncherTarget")"
      # The -L test matters on the switch that introduces this block: it forces
      # the copy even if a read-only symlink with identical contents is still
      # sitting at the target, which cmp alone would accept.
      if [[ -L "$euroLauncherTarget" ]] || ! cmp -s ${launcherDesktop} "$euroLauncherTarget"; then
        run install -m 644 ${launcherDesktop} "$euroLauncherTarget"
      fi
    '';

  # Euro-Office's desktop file claims text/plain, text/markdown and ~60 other
  # types, so installing it made .txt open in a spreadsheet editor behind an
  # encoding-chooser dialog. CSV and PDF are left with it deliberately.
  xdg.mimeApps = {
    enable = true;
    defaultApplications = {
      "text/plain" = [ "org.xfce.mousepad.desktop" ];
      "text/markdown" = [ "org.xfce.mousepad.desktop" ];
      "text/x-log" = [ "org.xfce.mousepad.desktop" ];
      "text/html" = [ "google-chrome.desktop" ];
      "x-scheme-handler/http" = [ "xfce4-web-browser.desktop" ];
      "x-scheme-handler/https" = [ "xfce4-web-browser.desktop" ];
      "x-scheme-handler/about" = [ "google-chrome.desktop" ];
      "x-scheme-handler/unknown" = [ "google-chrome.desktop" ];
      "x-scheme-handler/claude-cli" = [ "claude-code-url-handler.desktop" ];
    };
  };
}
