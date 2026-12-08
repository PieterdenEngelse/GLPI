{ config, pkgs, ... }:

# The virtual desktop is run at 120% of the panel's native 1920x1080, giving a
# 2304x1296 framebuffer that the GPU downsamples. Everything here exists to
# support that: the tools, the login-time applier, the interactive slider, its
# panel launcher, and the font compensation the downscale makes necessary.

let
  # Ours to choose: nothing outside this module refers to it.
  sliderLauncherFile = "screen-scale-slider.desktop";
in
{
  # xrandr comes from the system profile (xorg), not from here. yad supplies
  # the slider widget, because Xfce ships no panel slider plugin of its own.
  # xdotool and wmctrl are no longer used by these scripts but are kept: they
  # are the only window-scripting tools on the box.
  home.packages = with pkgs; [ xdotool wmctrl yad ];

  # Last item in the launcher group. Same two-key pattern as plugin-20: the
  # type, then the desktop file it launches. ID 23 -- see the registry in
  # xfce-panel.nix before allocating another.
  xfconf.settings.xfce4-panel = {
    "plugins/plugin-23" = "launcher";
    "plugins/plugin-23/items" = [ sliderLauncherFile ];
  };

  home.file = {
    # The interactive slider. See the script's own header for why xrandr
    # --scale is the right knob here and Xft/DPI is not.
    ".local/bin/screen-scale-slider" = {
      source = ../files/screen-scale-slider;
      executable = true;
    };

    # Applies the scale at login. xrandr scaling is runtime-only state, so
    # without this it reverts to 100% on every login.
    ".local/bin/screen-scale-apply" = {
      source = ../files/screen-scale-apply;
      executable = true;
    };

    ".config/autostart/screen-scale.desktop".text = ''
      [Desktop Entry]
      Type=Application
      Version=1.0
      Name=Screen scale 120%
      Comment=Grow the virtual desktop to 2304x1296 at login
      Exec=${config.home.homeDirectory}/.local/bin/screen-scale-apply 120
      Terminal=false
      StartupNotify=false
      OnlyShowIn=XFCE;
      X-GNOME-Autostart-enabled=true
    '';

    # org.xfce.settings.display is used rather than a prettier name because it
    # is one of the few with a real 24x24 raster in hicolor. Adwaita ships only
    # 16x16/scalable/symbolic, and this system has no gdk-pixbuf loaders.cache,
    # so an SVG-only icon renders blank -- the same trap as the logout icon.
    ".config/xfce4/panel/launcher-23/${sliderLauncherFile}".text = ''
      [Desktop Entry]
      Version=1.0
      Type=Application
      Name=Screen scale
      Comment=Fit more on screen by scaling the virtual desktop
      Exec=${config.home.homeDirectory}/.local/bin/screen-scale-slider
      Icon=org.xfce.settings.display
      Terminal=false
      StartupNotify=false
      Categories=Utility;X-XFCE;
    '';

    # The panel has no font setting of its own -- it inherits Gtk/FontName, so
    # lowering the theme font shrinks the panel along with everything else.
    # This pins the panel alone.
    #
    # XfcePanelWindowWrapper matters as much as the panel itself: external
    # plugins (systray, pulseaudio, systemload, actions, the battery) each run
    # in their own wrapper-2.0 process with a separate toplevel, so a rule
    # scoped to the panel window never reaches their text.
    #
    # 12pt is not arbitrary. At the 120% scale a 12pt font is 16px in the
    # framebuffer, which the 0.833 downscale lands back on the 13.3 physical px
    # that Sans 10 gave at 100%. Change the scale and this has to move with it
    # -- as must the clock's own fonts in xfce-panel.nix, which CSS cannot
    # reach. 100%:10pt  110%:11pt  120%:12pt  150%:15pt.
    ".config/gtk-3.0/gtk.css".text = ''
      #xfce4-panel, #XfcePanelWindow, #XfcePanelWindowWrapper { font-size: 12pt; }
    '';
  };
}
