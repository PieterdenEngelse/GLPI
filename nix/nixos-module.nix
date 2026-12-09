# services.glpi-inv: glpi-inv as a NixOS system service (installer plan 4.1).
#
#   imports = [ glpi-inv.nixosModules.default ];
#   services.glpi-inv = {
#     enable = true;
#     settings.GLPI_URL = "http://localhost:8080";
#   };
#   # credentials: /etc/glpi-inv/env, mode 0640 root:glpi-inv, written by you
#   # (or by sops/agenix), never by Nix. `glpi-inv print-env-template` shows
#   # every key. Until that file exists the service is skipped, not failed;
#   # after writing it: systemctl start glpi-inv.
#
# Runs as the static `glpi-inv` user, not DynamicUser: MariaDB's unix_socket
# login matches the OS user NAME, and `print-db-sql` creates
# 'glpi-inv'@'localhost' for exactly that.
#
# This laptop does not use it - it runs the Home Manager-style user unit
# from systemd/. Exported for other NixOS hosts.
self:
{ config, lib, pkgs, ... }:
let
  cfg = config.services.glpi-inv;
  common = import ./common.nix { inherit lib; };
  glpi-inv = common.wrapped {
    inherit pkgs;
    inherit (cfg) package settings;
    envFile = cfg.environmentFile;
  };
in
{
  options.services.glpi-inv = {
    enable = lib.mkEnableOption "glpi-inv, the GLPI inventory-agent dashboard";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.glpi-inv-static;
      defaultText = lib.literalExpression "glpi-inv.packages.\${system}.glpi-inv-static";
      description = "The glpi-inv package (web UI embedded).";
    };

    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = "/etc/glpi-inv/env";
      description = ''
        The env file with the credentials, as a string path OUTSIDE the
        store. Must exist, be readable by the glpi-inv group and NOT be
        world-readable - the service refuses to start otherwise. null: no
        file, settings and the unit environment only.
      '';
    };

    settings = common.settingsOption;

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Open the port GLPI_INV_BIND listens on. Off: the default bind is
        loopback, and the session cookie is not Secure - put TLS in front
        before exposing it.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = common.assertions {
      inherit (cfg) settings;
      envFile = cfg.environmentFile;
      envFileOptionName = "services.glpi-inv.environmentFile";
    };

    users.users.glpi-inv = {
      isSystemUser = true;
      group = "glpi-inv";
      description = "glpi-inv service";
    };
    users.groups.glpi-inv = { };

    # The directory only. The file holds credentials and is never Nix's.
    systemd.tmpfiles.rules = lib.optional (cfg.environmentFile == "/etc/glpi-inv/env")
      "d /etc/glpi-inv 0750 root glpi-inv - -";

    # The same wrapped command the unit runs, so by hand
    #   sudo -u glpi-inv glpi-inv check-config
    # checks exactly what the service uses.
    environment.systemPackages = [ glpi-inv ];

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      (lib.toInt (lib.last (lib.splitString ":" (cfg.settings.GLPI_INV_BIND or "127.0.0.1:3200"))))
    ];

    systemd.services.glpi-inv = {
      description = "glpi-inv - which GLPI inventory agents stopped reporting";
      wantedBy = [ "multi-user.target" ];
      after = [ "network-online.target" ] ++ lib.optional config.services.mysql.enable "mysql.service";
      wants = [ "network-online.target" ];
      # Installed but not started until the env file exists - the same
      # "stopped until configured" as the Linux packages and the MSI. A
      # failed condition SKIPS the unit; without it the service failed
      # during `nixos-rebuild switch` (no env file yet), and the switch
      # ended in "exit status 4" (found on this laptop, 2026-12-09). Not a
      # path unit: PathExists= would re-start the service after every
      # `systemctl stop` while the file exists.
      unitConfig.ConditionPathExists = lib.mkIf (cfg.environmentFile != null) cfg.environmentFile;
      serviceConfig = {
        User = "glpi-inv";
        Group = "glpi-inv";
        # settings and the env file come with the wrapper (common.wrapped).
        ExecStart = "${glpi-inv}/bin/glpi-inv";
        Restart = "on-failure";
        RestartSec = "5s";
        StateDirectory = "glpi-inv";
        LogsDirectory = "glpi-inv";
        # Same hardening as dist/linux/glpi-inv.service.
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      };
    };
  };
}
