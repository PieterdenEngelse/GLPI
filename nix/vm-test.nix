# VM test for services.glpi-inv (installer plan phase 5).
#
#   nix build .#checks.x86_64-linux.nixos-module -L
#
# One VM: a stub GLPI (four routes, enough for a login on both APIs), the
# module with credentials in /etc/glpi-inv/env, and checks that the service
# runs as glpi-inv, serves the embedded page, knows it is a system service,
# and that check-config passes against the stub.
self:
{ pkgs, ... }:
let
  # Shared with the container install tests (scripts/test-install.sh).
  stubGlpi = pkgs.writers.writePython3 "stub-glpi" { flakeIgnore = [ "E501" ]; }
    (builtins.readFile ./stub-glpi.py);
in
{
  name = "glpi-inv-nixos-module";

  nodes.machine = { ... }: {
    imports = [ self.nixosModules.default ];

    services.glpi-inv = {
      enable = true;
      settings = {
        GLPI_URL = "http://127.0.0.1:8080";
        GLPI_INV_BIND = "127.0.0.1:3200";
        RUST_LOG = "glpi_inv_backend=info,tower_http=warn";
      };
    };

    # In a real install the admin writes this file; Nix must not, because it
    # would land in the store. Test credentials only.
    environment.etc."glpi-inv/env" = {
      mode = "0640";
      group = "glpi-inv";
      text = ''
        GLPI_CLIENT_ID=test-client
        GLPI_CLIENT_SECRET=test-secret
        GLPI_USERNAME=inv
        GLPI_PASSWORD=test-password
      '';
    };

    systemd.services.stub-glpi = {
      wantedBy = [ "multi-user.target" ];
      before = [ "glpi-inv.service" ];
      serviceConfig.ExecStart = "${stubGlpi}";
    };
  };

  testScript = ''
    import json

    machine.wait_for_unit("stub-glpi.service")
    machine.wait_for_unit("glpi-inv.service")
    machine.wait_for_open_port(3200)

    with subtest("the unit and the shell run the same command"):
        execstart = machine.succeed("systemctl show -p ExecStart --value glpi-inv")
        onpath = machine.succeed("readlink -f $(command -v glpi-inv)").strip()
        assert onpath in execstart, (onpath, execstart)

    with subtest("runs as the glpi-inv system user, from the env file"):
        user = machine.succeed("systemctl show -p User --value glpi-inv").strip()
        assert user == "glpi-inv", user
        machine.succeed("journalctl -u glpi-inv | grep 'settings from /etc/glpi-inv/env'")

    with subtest("health, and the host it detected"):
        h = json.loads(machine.succeed("curl -sf http://127.0.0.1:3200/api/health"))
        assert h["status"] == "ok", h
        p = h["platform"]
        assert p["nixos"] and p["systemd"] and not p["systemd_user"], p

    with subtest("the page is the embedded bundle"):
        machine.succeed("journalctl -u glpi-inv | grep 'web bundle embedded'")
        html = machine.succeed("curl -sf http://127.0.0.1:3200/")
        js = [w for w in html.split('"') if w.endswith(".js")][0]
        ct = machine.succeed(
            f"curl -sfo /dev/null -w '%{{content_type}}' http://127.0.0.1:3200/{js.lstrip('/')}"
        )
        assert "javascript" in ct, ct

    with subtest("a user-session page answers 501 under a system service"):
        code = machine.succeed(
            "curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:3200/api/service/status"
        ).strip()
        assert code == "501", code

    with subtest("plain `glpi-inv check-config` sees the service's settings"):
        # The bug this guards: settings lived only in the unit's Environment=,
        # so check-config by hand silently used defaults instead. GLPI_URL
        # here comes from `settings`, not the env file, and the default
        # (http://localhost:8080) would ALSO reach the stub - so only the
        # exact address proves which configuration was checked.
        out = machine.succeed("runuser -u glpi-inv -- glpi-inv check-config")
        print(out)
        assert "ok    env file         /etc/glpi-inv/env" in out, out
        assert "ok    GLPI API v2.3    http://127.0.0.1:8080" in out, out
        assert "ok    GLPI API v1" in out, out
        assert "ok    web UI" in out, out

    with subtest("a world-readable env file stops the service"):
        machine.succeed("chmod o+r /etc/glpi-inv/env")
        machine.succeed("systemctl restart glpi-inv || true")
        machine.wait_until_succeeds(
            "journalctl -u glpi-inv | grep 'readable by every user'"
        )
        machine.succeed("chmod o-r /etc/glpi-inv/env")
  '';
}
