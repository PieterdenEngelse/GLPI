{ pkgs, ... }:

# HeidiSQL: the panel button, and the sandbox that lets it find a client
# library at all.
#
# The application is a system package (environment.systemPackages); this
# module is the button and the environment around it. ID 25 -- see the
# registry in xfce-panel.nix before allocating another.

let
  # Ours to choose: nothing outside this module refers to it.
  launcherFile = "heidisql.desktop";

  # WHY THIS EXISTS AT ALL, because it looks absurd without the reason.
  #
  # HeidiSQL builds its client-library list by running `/sbin/ldconfig -p` and
  # matching the output against regexes compiled into the binary -- for this
  # database, ^\s*lib(mysqlclient|mariadb|perconaserverclient)\.[^=]+=>\s*(\S+)$
  # Read out of the binary: "/sbin/ldconfig" is the ONLY occurrence of that
  # name in it, as an absolute path, so there is no PATH fallback to hijack.
  #
  # NixOS has no /sbin at all, no /etc/ld.so.cache, and its ldconfig reports
  # "Can't open cache file" with zero entries. So the list is always empty,
  # the Library field stays empty and disabled, and every connection fails
  # with "No library selected" -- including after writing a path straight
  # into settings.json, because the field is re-derived at every start.
  #
  # This shim answers that question honestly instead: it reports what is
  # actually present in the library directories, in the format those parsers
  # expect, and delegates anything other than -p to the real ldconfig.
  ldconfigShim = pkgs.writeShellScript "ldconfig-ld-so-cache-less" ''
    [ "$1" = "-p" ] || exec /run/current-system/sw/bin/ldconfig "$@"
    printf '\tlibraries found by the NixOS shim: (synthetic listing)\n'
    for dir in ${pkgs.libmysqlclient}/lib/mariadb /run/current-system/sw/lib "$HOME"/.nix-profile/lib; do
      [ -d "$dir" ] || continue
      for so in "$dir"/lib*.so*; do
        [ -e "$so" ] || continue
        printf '\t%s (libc6,x86-64) => %s\n' "''${so##*/}" "$so"
      done
    done
  '';
in
{
  # The sandbox exists for ONE mount: /sbin/ldconfig. Everything else is bound
  # straight through, so this is not isolation and is not meant to be -- the
  # app keeps full access to the session, the X socket, dbus and the home
  # directory. bwrap is simply the only way to make an absolute path exist for
  # one process without touching the system.
  #
  # --tmpfs / first, and that is the crux: binding the host root read-only
  # leaves nowhere to create /sbin ("Can't create file /sbin: Permission
  # denied"), while a tmpfs root can hold the new directory with the real
  # trees bound back into it.
  #
  # NO --die-with-parent. Units restarting during a `home-manager switch` take
  # bwrap children with them when that flag is set, which looks exactly like
  # an application crash and leaves no coredump.
  #
  # Verified end to end on a virtual display before this was committed: the
  # app runs /sbin/ldconfig -p inside the sandbox (execve = 0), the Library
  # field comes up populated and enabled, and pressing Open reaches MariaDB --
  # failing with "Access denied ... (using password: NO)", which is the server
  # talking, not the loader.
  home.file.".local/bin/heidisql" = {
    executable = true;
    text = ''
      #!/bin/sh
      binds=""
      for d in /nix /run /etc /home /proc /sys /dev /tmp /var /bin /usr /lib64; do
        [ -e "$d" ] && binds="$binds --dev-bind $d $d"
      done
      # Unquoted on purpose: these are separate arguments, not one string.
      exec ${pkgs.bubblewrap}/bin/bwrap --tmpfs / $binds \
        --dir /sbin --ro-bind ${ldconfigShim} /sbin/ldconfig \
        /run/current-system/sw/bin/heidisql "$@"
    '';
  };

  # The same two-key pattern as plugin-20 and plugin-23: the type, then the
  # desktop file it launches.
  xfconf.settings.xfce4-panel = {
    "plugins/plugin-25" = "launcher";
    "plugins/plugin-25/items" = [ launcherFile ];
  };

  # The panel reads a launcher's own copy under launcher-<id>/. Exec is the
  # bare command so it resolves to the wrapper above through the session PATH,
  # where ~/.local/bin comes first and the system profile eighth -- which is
  # what makes the menu and the app finder get the sandbox too, not just this
  # button.
  #
  # Icon=heidisql resolves to hicolor/256x256/apps/heidisql.png from the
  # package. That it is a raster matters here: there is no gdk-pixbuf
  # loaders.cache on this system, so an SVG-only icon renders as a blank
  # button -- the trap documented in screen-scale.nix for the slider icon.
  home.file.".config/xfce4/panel/launcher-25/${launcherFile}".text = ''
    [Desktop Entry]
    Version=1.0
    Type=Application
    Name=HeidiSQL
    Comment=Client for MariaDB, MySQL, PostgreSQL, SQLite and SQL Server
    Exec=heidisql
    Icon=heidisql
    Categories=Development;Database
    Terminal=false
    StartupNotify=true
  '';
}
