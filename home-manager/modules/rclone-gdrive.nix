{ config, lib, pkgs, ... }:

# Google Drive as an ordinary directory, mounted over FUSE by rclone.
#
# Why rclone here when OneDrive gets gvfs: gvfs deleted its google backend
# upstream in 1.58 -- libgdata went unmaintained and Google retired the
# out-of-band OAuth flow it relied on. This system runs gvfs 1.60, which ships
# no google.mount and no gvfsd-google, so there is nothing to switch on and
# Thunar cannot reach Drive through a backend at all. A FUSE mount sidesteps
# the question entirely: Thunar browses a directory and no backend is involved.
#
# The OAuth token is deliberately NOT declared here. It lives in
# ~/.config/rclone/rclone.conf, written by a one-off interactive `rclone
# config` whose remote must be named "gdrive" to match the ExecStart below.
# That step ends at a browser consent screen so it cannot be automated, and the
# refresh token is a secret that has no business in the world-readable Nix
# store. Until it exists this unit just fails and retries; nothing else breaks.

let
  mountPoint = "${config.home.homeDirectory}/GoogleDrive";
  rcloneConf = "${config.home.homeDirectory}/.config/rclone/rclone.conf";
in
{
  systemd.user.services.rclone-gdrive = {
    Unit = {
      Description = "Google Drive (rclone FUSE mount)";
      Documentation = "man:rclone-mount(1)";
    };

    Service = {
      # rclone raises READY=1 on NOTIFY_SOCKET once the mountpoint is actually
      # live, so a Thunar window opened the instant we log in never sees a
      # half-built directory. Confirmed by experiment, not taken from the docs:
      # a Type=notify unit reaches active/running instead of hanging in
      # activating until TimeoutStartSec.
      Type = "notify";

      # systemd hands user services no PATH at all, and rclone shells out to
      # fusermount3 to both mount and unmount. Only the setuid copy under
      # /run/wrappers/bin may do that as a normal user; the one inside the
      # fuse3 store path is not setuid and fails with "fuse: device not found".
      Environment = [ "PATH=/run/wrappers/bin:/run/current-system/sw/bin" ];

      ExecStartPre = "${pkgs.coreutils}/bin/mkdir -p ${mountPoint}";

      # Config and cache paths are spelled out absolutely, as rclone's own
      # systemd guidance asks: it warns that tilde expansion is not available
      # to a unit. --dir-cache-time is 1m rather than the 5m default so edits
      # made in Drive's web UI turn up here reasonably promptly, and --umask
      # keeps the mount private to this user.
      ExecStart = lib.concatStringsSep " " [
        "${pkgs.rclone}/bin/rclone mount gdrive: ${mountPoint}"
        "--config=${rcloneConf}"
        "--cache-dir=${config.home.homeDirectory}/.cache/rclone"
        "--vfs-cache-mode=writes"
        "--dir-cache-time=1m"
        "--umask=077"
        "--log-level=INFO"
      ];

      # Lazy unmount, and tolerant of failing. rclone unmounts itself on
      # SIGTERM, but that unmount loses to anything still sitting in the
      # directory -- a Thunar window, a shell with it as $PWD -- and leaves the
      # mount stale. -z detaches regardless; the leading "-" means this is
      # still a clean stop when rclone already got there first.
      ExecStop = "-/run/wrappers/bin/fusermount3 -uz ${mountPoint}";

      # rclone traps SIGTERM, unmounts, and then exits 143 (128+15) under its
      # own steam rather than dying by the signal, which systemd reports as a
      # failed unit on every single logout. Measured rather than assumed:
      # Result=exit-code with ExecMainCode=1 (CLD_EXITED), ExecMainStatus=143.
      SuccessExitStatus = 143;

      # There is no user-level network-online.target to order against, so a
      # login that beats DHCP is handled by retrying instead of by ordering.
      Restart = "on-failure";
      RestartSec = 10;
    };

    Install.WantedBy = [ "default.target" ];
  };
}
