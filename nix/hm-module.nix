# services.glpi-inv for Home Manager: glpi-inv as a systemd USER service,
# the shape this laptop runs today (installer plan 4.1).
#
#   imports = [ glpi-inv.homeManagerModules.default ];
#   services.glpi-inv.enable = true;
#
# Credentials in ~/.config/glpi-inv/env (mode 600), which the binary finds
# on its own - Nix never sees them. A user unit keeps what a system service
# cannot have: the Service page (systemctl --user, journalctl --user) and the
# polkit-based db-restart/db-copy scripts.
#
# Migrating this laptop to it replaces `just deploy`'s copy in
# ~/.local/lib/glpi-inv; check `git status` first, a dirty tree makes the
# switch a long Rust build.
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
    enable = lib.mkEnableOption "glpi-inv as a systemd user service";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.glpi-inv-static;
      defaultText = lib.literalExpression "glpi-inv.packages.\${system}.glpi-inv-static";
      description = "The glpi-inv package (web UI embedded).";
    };

    environmentFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/user/1000/secrets/glpi-inv.env";
      description = ''
        An env file elsewhere than the default ~/.config/glpi-inv/env, as a
        string path outside the store. null: the binary looks in its default
        places.
      '';
    };

    settings = common.settingsOption;
  };

  config = lib.mkIf cfg.enable {
    assertions = common.assertions {
      inherit (cfg) settings;
      envFile = cfg.environmentFile;
      envFileOptionName = "services.glpi-inv.environmentFile";
    };

    # The same wrapped command the unit runs: `glpi-inv check-config` in a
    # shell checks exactly what the service uses.
    home.packages = [ glpi-inv ];

    systemd.user.services.glpi-inv = {
      Unit = {
        Description = "glpi-inv - which GLPI inventory agents stopped reporting";
        After = [ "network-online.target" ];
        Wants = [ "network-online.target" ];
        # Skipped, not failed, until the env file exists (see the NixOS
        # module). %h: the user's home, as systemd expands it.
        ConditionPathExists =
          if cfg.environmentFile != null then cfg.environmentFile else "%h/.config/glpi-inv/env";
      };
      Service = {
        # settings and the env file come with the wrapper (common.wrapped).
        ExecStart = "${glpi-inv}/bin/glpi-inv";
        Restart = "on-failure";
        RestartSec = "5s";
      };
      Install.WantedBy = [ "default.target" ];
    };
  };
}
