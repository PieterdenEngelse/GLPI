{ config, lib, pkgs, ... }:

# OneDrive as an ordinary directory, mounted over FUSE by rclone.
#
# A deliberate mirror of ./rclone-gdrive.nix: same unit shape, same flags,
# same handling of the secret, with only the remote name and the mount point
# different. Keeping the two identical means one set of facts to remember and
# one place to look when either of them breaks.
#
# THIS ALSO CORRECTS ITS SIBLING. rclone-gdrive.nix explains itself by saying
# OneDrive "gets gvfs" and that only Drive is left needing a FUSE mount. That
# is not true on this system: gvfs 1.60.3 ships no onedrive.mount and no
# msgraph helper at all - checked 2026-11-12 against share/gvfs/mounts and
# libexec in the store path - so GOA can hold a Microsoft account that nothing
# here is able to mount, and Thunar has no backend to reach it through. rclone
# is the only route to OneDrive on this machine, not a preference between two.
#
# The OAuth token is deliberately NOT declared here, for the same reason as
# Drive: it lives in ~/.config/rclone/rclone.conf, written by a one-off
# interactive `rclone config` whose remote must be named "onedrive" to match
# the ExecStart below. That flow ends at a browser consent screen so it cannot
# be automated, and a refresh token has no business in the world-readable Nix
# store. Until the remote exists this unit just fails and retries on its
# timer; nothing else on the system is affected.

let
  mountPoint = "${config.home.homeDirectory}/OneDrive";
  rcloneConf = "${config.home.homeDirectory}/.config/rclone/rclone.conf";
in
{
  systemd.user.services.rclone-onedrive = {
    Unit = {
      Description = "OneDrive (rclone FUSE mount)";
      Documentation = "man:rclone-mount(1)";
    };

    Service = {
      # Every value here is reasoned out in ./rclone-gdrive.nix and is copied
      # rather than re-derived, so the two units cannot drift: Type=notify so
      # the mountpoint is live before anything browses it; an explicit PATH
      # because systemd hands user services none and only the setuid
      # fusermount3 under /run/wrappers/bin may mount as a normal user;
      # absolute config and cache paths because a unit gets no tilde
      # expansion; and SuccessExitStatus 143 because rclone traps SIGTERM and
      # exits 128+15 under its own steam, which systemd otherwise reports as a
      # failed unit on every logout.
      Type = "notify";

      Environment = [ "PATH=/run/wrappers/bin:/run/current-system/sw/bin" ];

      ExecStartPre = "${pkgs.coreutils}/bin/mkdir -p ${mountPoint}";

      ExecStart = lib.concatStringsSep " " [
        "${pkgs.rclone}/bin/rclone mount onedrive: ${mountPoint}"
        "--config=${rcloneConf}"
        "--cache-dir=${config.home.homeDirectory}/.cache/rclone"
        "--vfs-cache-mode=writes"
        "--dir-cache-time=1m"
        "--umask=077"
        "--log-level=INFO"
      ];

      ExecStop = "-/run/wrappers/bin/fusermount3 -uz ${mountPoint}";

      SuccessExitStatus = 143;
      Restart = "on-failure";
      RestartSec = 10;
    };

    Install.WantedBy = [ "default.target" ];
  };
}
