{ config, ... }:

# Apps started at login: herdr full screen with `claude -c` in it, and Chrome.
# XDG autostart, the same mechanism as screen-scale.nix; Xfce runs these after
# the panel and window manager are up.
{
  home.file = {
    ".local/bin/herdr-boot" = {
      source = ../files/herdr-boot;
      executable = true;
    };

    ".config/autostart/herdr.desktop".text = ''
      [Desktop Entry]
      Type=Application
      Version=1.0
      Name=herdr
      Comment=herdr full screen, with claude -c in its "claude" workspace
      Exec=${config.home.homeDirectory}/.local/bin/herdr-boot
      Terminal=false
      StartupNotify=false
      OnlyShowIn=XFCE;
      X-GNOME-Autostart-enabled=true
    '';

    # Chrome comes from the system profile, not from here.
    ".config/autostart/google-chrome.desktop".text = ''
      [Desktop Entry]
      Type=Application
      Version=1.0
      Name=Google Chrome
      Exec=google-chrome-stable
      Terminal=false
      StartupNotify=false
      OnlyShowIn=XFCE;
      X-GNOME-Autostart-enabled=true
    '';
  };
}
