# VM test: enabling services.glpi-inv by a real SWITCH, before any env file
# exists - the path a user takes with `nixos-rebuild switch`.
#
#   nix build .#checks.x86_64-linux.nixos-module-switch -L
#
# Written after the first real install on this laptop (2026-12-09): the
# service started during the switch, failed for want of its env file, and
# switch-to-configuration exited 4. The other VM tests boot a configuration
# directly and never switch, so they could not see it.
#
# The machine boots WITHOUT glpi-inv; a specialisation has it enabled. The
# test switches to that, as nixos-rebuild would, then follows docs/install.md.
self:
{ pkgs, ... }:
let
  stubGlpi = pkgs.writers.writePython3 "stub-glpi" { flakeIgnore = [ "E501" ]; }
    (builtins.readFile ./stub-glpi.py);
in
{
  name = "glpi-inv-nixos-module-switch";

  nodes.machine = { lib, ... }: {
    imports = [ self.nixosModules.default ];
    security.sudo.wheelNeedsPassword = false;
    users.users.admin = { isNormalUser = true; extraGroups = [ "wheel" ]; };
    systemd.services.stub-glpi = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${stubGlpi}";
    };
    specialisation.with-glpi-inv.configuration = {
      services.glpi-inv = {
        enable = true;
        settings.GLPI_URL = "http://127.0.0.1:8080";
      };
    };
  };

  testScript = ''
    machine.wait_for_unit("multi-user.target")
    machine.wait_for_unit("stub-glpi.service")
    machine.fail("systemctl cat glpi-inv")  # not part of the base system
    # Resolved now: after the first switch /run/current-system IS the
    # specialisation, which has no specialisation/ of its own.
    target = machine.succeed("readlink -f /run/current-system/specialisation/with-glpi-inv").strip()

    with subtest("switching to the configuration with glpi-inv succeeds, no env file yet"):
        rc, out = machine.execute(
            f"{target}/bin/switch-to-configuration test 2>&1"
        )
        print(out)
        assert rc == 0, f"switch-to-configuration exited {rc}"

    with subtest("the service is skipped, not failed, and says why"):
        machine.fail("systemctl is-failed glpi-inv")
        machine.fail("systemctl is-active glpi-inv")
        cond = machine.succeed("systemctl show -p ConditionResult --value glpi-inv").strip()
        assert cond == "no", cond
        machine.succeed("test -d /etc/glpi-inv")

    with subtest("docs/install.md: write the env file, check, start"):
        machine.succeed("runuser -u admin -- sh -c 'glpi-inv print-env-template | sudo tee /etc/glpi-inv/env >/dev/null'")
        machine.succeed("runuser -u admin -- sh -c 'sudo chmod 0640 /etc/glpi-inv/env && sudo chgrp glpi-inv /etc/glpi-inv/env'")
        machine.succeed("sed -i -e 's/^GLPI_CLIENT_ID=$/GLPI_CLIENT_ID=c/' -e 's/^GLPI_CLIENT_SECRET=$/GLPI_CLIENT_SECRET=s/' -e 's/^GLPI_USERNAME=$/GLPI_USERNAME=inv/' -e 's/^GLPI_PASSWORD=$/GLPI_PASSWORD=p/' /etc/glpi-inv/env")
        print(machine.succeed("runuser -u admin -- sudo -u glpi-inv glpi-inv check-config"))
        machine.succeed("runuser -u admin -- sudo systemctl start glpi-inv")
        machine.wait_for_open_port(3200)
        machine.succeed("curl -sf http://127.0.0.1:3200/ | grep -q '\\.js'")

    with subtest("a later switch with the service running also succeeds"):
        rc, out = machine.execute(
            f"{target}/bin/switch-to-configuration test 2>&1"
        )
        assert rc == 0, f"second switch exited {rc}: {out}"
        machine.succeed("systemctl is-active glpi-inv")

    with subtest("stop means stop"):
        machine.succeed("systemctl stop glpi-inv")
        machine.sleep(3)
        machine.fail("systemctl is-active glpi-inv")
  '';
}
