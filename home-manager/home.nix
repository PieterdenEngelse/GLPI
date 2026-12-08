{ ... }:

# Entry point only. Everything substantive lives in ./modules -- see each file
# for the reasoning behind its own settings.
#
# Adding a module: drop it in ./modules and add it to the imports list below.
# Home Manager merges across modules, so two files may both contribute to
# e.g. xfconf.settings.xfce4-panel -- but never to the same *key*, which is a
# hard evaluation error.

{
  imports = [
    ./modules/xfce-panel.nix       # panel layout, plugin types, ID registry
    ./modules/xfce-appearance.nix  # icon theme (battery artwork), workspace names
    ./modules/screen-scale.nix     # 120% virtual desktop + its slider and fonts
    ./modules/euro-office.nix      # its launcher and file associations
    ./modules/screenshots.nix      # screenshot keys, region wrapper, logout icon
    ./modules/neovim.nix           # editor, with init.lua generated from initLua
    ./modules/rclone-gdrive.nix    # Google Drive FUSE mount (gvfs cannot do Drive)
    ./modules/rclone-onedrive.nix  # OneDrive FUSE mount (this gvfs has no onedrive backend)
    ./modules/heidisql.nix         # panel launcher for HeidiSQL (plugin 25)
    ./modules/herdr.nix
    ./modules/clipman.nix        # clipboard manager autostart + image history
    ./modules/login-apps.nix     # herdr full screen with claude -c, and Chrome, at login
    
  ];

  home.username = "pde";
  home.homeDirectory = "/home/pde";
  # Marks which Home Manager release this config was written against. It is not
  # an upgrade knob: leave it alone so modules whose defaults changed keep their
  # old behaviour instead of silently rewriting files.
  home.stateVersion = "26.05";

  programs.home-manager.enable = true;

  # Do not let Home Manager restart user services on switch.
  #
  # The default (true) runs sd-switch, which restarts every changed unit --
  # and on this machine that takes xfconf.service with it, killing the Xfce
  # panel and SIGKILLing any `bwrap --die-with-parent` sandboxed app. It looks
  # exactly like a crash and leaves no coredump.
  #
  # "suggest" makes the switch print the systemctl commands instead, for you
  # to run. The cost: a changed service keeps running the OLD version until
  # you do. If something behaves like the previous generation after a switch,
  # this is why -- re-read the printed commands.
  systemd.user.startServices = "suggest";

  # Written into xfconf at activation with xfconf-query. Note what that does
  # and does not mean: Home Manager *sets* these keys, it does not own the
  # channel. Anything changed through the Xfce GUI that is not listed in a
  # module survives; anything that is listed gets reset on the next switch. So
  # the GUI is still usable for experimenting -- just copy the result back into
  # the relevant module or it reverts.
  xfconf.enable = true;
}
