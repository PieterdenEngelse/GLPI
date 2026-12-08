{ config, ... }:

# The clipboard manager, and the one setting that makes it work for images.
#
# Why this module exists at all: xfce4-clipman-plugin is already in
# configuration.nix systemPackages, put there precisely so clipboard contents
# outlive the app that produced them -- but nothing ever started it. The
# package ships share/applications/xfce4-clipman.desktop, whose own Comment
# calls it a "Clipboard Manager Autostart File", yet share/applications is not
# an autostart directory. Xfce reads ~/.config/autostart, so the entry below is
# what actually launches it.
#
# What goes wrong without it: an X11 selection is owned by a live process, not
# by the server. `xfce4-screenshooter -r -c` -- what the Shift+F11 wrapper in
# screenshots.nix runs -- copies the region and then exits, and the image dies
# with it. The notification still says "Screenshot copied", so it reads as a
# paste problem rather than a missing daemon. clipman takes ownership of the
# selection and keeps serving it after the producer is gone.
{
  # Deliberately NOT added to home.packages: the binary comes from the system
  # profile (configuration.nix), and a second copy in the user profile would
  # put two versions on PATH with no way to tell which one the panel loaded.
  # Absolute path for the same reason screen-scale.nix uses one -- an autostart
  # entry should not depend on how PATH happens to be built at session start.
  home.file.".config/autostart/xfce4-clipman.desktop".text = ''
    [Desktop Entry]
    Type=Application
    Version=1.0
    Name=Clipboard manager
    Comment=Keep clipboard contents after the producing application exits
    Exec=/run/current-system/sw/bin/xfce4-clipman
    Terminal=false
    StartupNotify=false
    OnlyShowIn=XFCE;
    X-GNOME-Autostart-enabled=true
  '';

  # Images are the whole point here and they are off by default: clipman keeps
  # at most max-images-in-history of them, and with the key unset the built-in
  # default drops them, so screenshots vanish while text survives. That split
  # is the symptom to recognise. 5 is a few captures' worth -- each one is
  # written out as a PNG under ~/.cache/xfce4/clipman/, so this is disk, not
  # just RAM.
  #
  # Home Manager sets this key, it does not own the channel: raising it in the
  # clipman GUI works for experimenting but reverts on the next switch unless
  # it is copied back here. See the xfconf note in home.nix.
  xfconf.settings.xfce4-clipman = {
    "settings/max-images-in-history" = 5;
  };
}
