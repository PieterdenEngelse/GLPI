# Shared by the NixOS and Home Manager modules (installer plan 4.1).
{ lib }:
rec {
  # Settings that hold credentials. `settings` renders into the unit's
  # Environment=, which lands in the world-readable store - so these are
  # refused at evaluation and belong in the env file. Mirrors `secret: true`
  # in backend/src/settings.rs.
  secretSettings = [
    "GLPI_CLIENT_ID"
    "GLPI_CLIENT_SECRET"
    "GLPI_USERNAME"
    "GLPI_PASSWORD"
    "GLPI_DB_URL"
  ];

  settingsOption = lib.mkOption {
    type = with lib.types; attrsOf (oneOf [ str int bool ]);
    default = { };
    example = {
      GLPI_URL = "http://localhost:8080";
      GLPI_INV_SAMPLER = true;
    };
    description = ''
      Non-secret settings, as environment variables. `true` becomes `1`.
      Every key is listed by `glpi-inv print-env-template`. Credentials
      (${lib.concatStringsSep ", " secretSettings}) are refused here: they
      would land in the world-readable Nix store. Put them in the env file.
    '';
  };

  # The `glpi-inv` both the unit and a person at the shell run: the package's
  # binary wrapped with `settings` and the env file location as environment
  # DEFAULTS (makeWrapper --set-default).
  #
  # Why a wrapper and not the unit's Environment=: settings that live only in
  # the unit are invisible to anything run outside it, so `glpi-inv
  # check-config` by hand checked a different configuration than the service
  # ran - a GLPI_URL from settings was silently ignored (caught by the VM
  # test, 2026-12-09). With one wrapped command there is one definition.
  #
  # --set-default, so a variable already in the environment still wins -
  # the same rule the binary applies to its env file. A key in both
  # `settings` and the env file: settings win, being environment.
  #
  # GLPI_INV_ENV_FILE rather than --config: a flag would have to come after
  # the subcommand, and a wrapper can only prepend.
  wrapped = { pkgs, package, settings, envFile }:
    pkgs.runCommand "glpi-inv-configured-${package.version or "0"}"
      {
        nativeBuildInputs = [ pkgs.makeWrapper ];
        meta.mainProgram = "glpi-inv";
      }
      ''
        makeWrapper ${package}/bin/glpi-inv $out/bin/glpi-inv ${lib.concatStringsSep " " (
          lib.mapAttrsToList (k: v: "--set-default ${lib.escapeShellArg k} ${lib.escapeShellArg v}")
            (toEnv settings // lib.optionalAttrs (envFile != null) { GLPI_INV_ENV_FILE = envFile; }))}
      '';

  toEnv = settings:
    lib.mapAttrs (_: v: if lib.isBool v then (if v then "1" else "0") else toString v) settings;

  assertions = { settings, envFile, envFileOptionName }: [
    {
      assertion = lib.intersectLists secretSettings (lib.attrNames settings) == [ ];
      message = "glpi-inv: ${lib.concatStringsSep ", " (lib.intersectLists secretSettings (lib.attrNames settings))} must go in ${envFileOptionName}, not settings: settings are copied into the world-readable Nix store.";
    }
    {
      assertion = envFile == null || !(lib.hasPrefix builtins.storeDir (toString envFile));
      message = "glpi-inv: ${envFileOptionName} is a Nix store path, which every local user can read. Give a path outside the store as a string, e.g. \"/etc/glpi-inv/env\".";
    }
  ];
}
