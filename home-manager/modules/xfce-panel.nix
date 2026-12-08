{ config, ... }:

# The panel itself: which plugins exist, in what order, and how each behaves.
# Plugins belonging to a single feature are declared next to that feature
# instead -- plugin-20 in euro-office.nix, plugin-23 in screen-scale.nix --
# because xfconf.settings merges across modules.
#
# PLUGIN ID REGISTRY. These are allocated by hand and a clash silently breaks
# the panel, so keep this list current when adding one:
#
# 24 is listed as free but is NOT the next one to take. Its module
# (nixdash.nix) was removed, and dropping the ID from plugin-ids below is
# all this file can do: the /plugins/plugin-24 xfconf subtree it wrote
# survives, for the same reason panel-2's did -- resetting an absent
# property makes xfconf-query exit non-zero and would break every later
# switch. Reusing 24 inherits those keys. Purge them by hand first:
#   xfconf-query -c xfce4-panel -p /plugins/plugin-24 -r -R
#
#   1  applicationsmenu     13 launcher (Terminal)      20 launcher (Euro-Office)
#   2  tasklist             14 launcher (File Manager)  21 systemload
#   3  separator (spring)   15 launcher (Web Browser)   22 power-manager-plugin
#   4  pager                16 launcher (App Finder)    23 launcher (Screen scale)
#   5  separator (spring)   17 separator                24 -- free, stale xfconf
#   6  systray              18 directorymenu            25 launcher (HeidiSQL)
#   7  separator            19 pulseaudio               -- next free: 26
#   8  clock                11 showdesktop
#   9  separator            12 separator
#   10 actions

{
  xfconf.settings.xfce4-panel = {
    # One panel only. The bottom dock used to be panel-2; everything it held
    # now lives on panel-1, so the panel list drops to a single entry.
    #
    # This key is what xfce4-panel iterates: a panel whose number is absent
    # here is not drawn, whatever /panels/panel-2/* still says. That leftover
    # subtree was purged once by hand -- Home Manager cannot do it, because
    # resetting an already-absent property makes xfconf-query exit non-zero,
    # which would break every later switch.
    "panels" = [ 1 ];

    # Panel 1, left to right:
    #   Applications | window buttons | <spring>
    #   | workspaces | Terminal File-Manager Web-Browser App-Finder Places
    #     Screen-scale HeidiSQL | Euro-Office, power buttons | <spring>
    #   | tray, volume, battery, CPU/MEM, clock, Show Desktop
    #
    # Plugins 11-18 are the ex-dock ones. 12 and 17 are the separators that
    # used to bracket the dock's launchers and keep that job here: they are
    # what makes the launchers read as one group rather than as loose icons
    # abutting the workspace switcher.
    "panels/panel-1/plugin-ids" = [
      1 2 3
      4 12 13 14 15 16 18 23 25 17 20 10
      5 6 19 22 21 7 8 11 9
    ];
    # 24 on a 26px panel is as large as icons go without growing the panel.
    # 0 would mean "automatic", which deliberately leaves padding and is smaller.
    "panels/panel-1/icon-size" = { type = "uint"; value = 24; };

    # Plugin types for the ex-dock plugins. Without the type key the panel does
    # not know what these numbers are, and a fresh xfconf would come up with
    # gaps where the icons should be. The four launchers' desktop files live in
    # ~/.config/xfce4/panel/launcher-1{3,4,5,6}/ and are deliberately NOT
    # declared here -- xfce4-panel created them and still owns them.
    "plugins/plugin-11" = "showdesktop";
    "plugins/plugin-12" = "separator";
    "plugins/plugin-13" = "launcher";
    "plugins/plugin-14" = "launcher";
    "plugins/plugin-15" = "launcher";
    "plugins/plugin-16" = "launcher";
    "plugins/plugin-17" = "separator";
    "plugins/plugin-18" = "directorymenu";
    "plugins/plugin-18/base-directory" = config.home.homeDirectory;

    # Style 0 is the plain vertical line. These two bracket the launcher
    # group; the springs (3 and 5) are the ones set to expand.
    "plugins/plugin-12/style" = 0;
    "plugins/plugin-17/style" = 0;

    # Two transparent separators set to expand. Xfce has no "centre" anchor;
    # a spring either side is the idiom that centres what sits between them.
    "plugins/plugin-3/expand" = true;
    "plugins/plugin-5/expand" = true;

    # Window buttons.
    "plugins/plugin-2/grouping" = 1;

    # Workspace switcher: names, not thumbnails and not bare numbers.
    "plugins/plugin-4/miniature-view" = false;
    "plugins/plugin-4/numbering" = false;

    # Clock. digital-layout 3 is "Time Only" -- the combo order is
    # 0 Date-then-time, 1 Time-then-date, 2 Date Only, 3 Time Only. Putting the
    # whole string through the single time label is what keeps it to one row;
    # layout 1 renders two labels and the second one carries the year.
    "plugins/plugin-8/mode" = 2;
    "plugins/plugin-8/digital-layout" = 3;
    "plugins/plugin-8/digital-time-format" = "%a %e %b  %H:%M";
    "plugins/plugin-8/digital-date-format" = "%a %e %b";
    "plugins/plugin-8/tooltip-format" = "%A %d %B %Y, %H:%M:%S";
    # The clock renders its own text with its own Pango font description, so
    # the gtk.css panel rule in screen-scale.nix cannot reach it. Sans 12 here
    # is the same compensation for the 120% scale -- see that module.
    "plugins/plugin-8/digital-time-font" = "Sans 12";
    "plugins/plugin-8/digital-date-font" = "Sans 12";

    # Shutdown / restart / logout as three direct buttons.
    # ask-confirmation is deliberately false: these act immediately.
    "plugins/plugin-10/appearance" = 0;
    "plugins/plugin-10/ask-confirmation" = false;
    "plugins/plugin-10/items" = [
      "+shutdown" "+restart" "+logout"
      "-logout-dialog" "-lock-screen" "-switch-user"
      "-suspend" "-hibernate" "-hybrid-sleep" "-separator"
    ];

    # Battery indicator. In 4.20 the daemon itself draws nothing: neither
    # xfce4-power-manager nor -settings contains a tray-icon code path
    # (checked with grep -a over both binaries), so this plugin is what puts
    # a battery on screen. The daemon supplies the data either way, which is
    # why nothing else looked wrong while the icon was simply never there.
    #
    # The plugin .so does carry its own show-tray-icon, show-panel-label and
    # show-presentation-indicator keys. None are set here, so the plugin
    # defaults apply and its Properties dialog stays authoritative.
    "plugins/plugin-22" = "power-manager-plugin";

    # CPU and memory bars. swap/network/uptime are off on purpose; clicking a
    # bar opens the task manager.
    "plugins/plugin-21" = "systemload";
    "plugins/plugin-21/cpu/enabled" = true;
    "plugins/plugin-21/cpu/use-label" = true;
    "plugins/plugin-21/cpu/label" = "CPU";
    "plugins/plugin-21/memory/enabled" = true;
    "plugins/plugin-21/memory/use-label" = true;
    "plugins/plugin-21/memory/label" = "MEM";
    "plugins/plugin-21/swap/enabled" = false;
    "plugins/plugin-21/network/enabled" = false;
    "plugins/plugin-21/uptime/enabled" = false;
    "plugins/plugin-21/timeout-seconds" = true;
    "plugins/plugin-21/timeout" = { type = "uint"; value = 1; };
    "plugins/plugin-21/system-monitor-command" = "xfce4-taskmanager";
  };
}
