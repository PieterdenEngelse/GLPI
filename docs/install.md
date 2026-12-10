# Installing glpi-inv

glpi-inv is one program with its web page built in. Every install does the
same four things, whatever the platform:

1. **Install** the package. It installs the service **stopped**.
2. **Fill in the env file** - the GLPI address and an API client. Every
   setting is listed and explained in the file itself
   (`glpi-inv print-env-template` prints it again).
3. **Check it:** `glpi-inv check-config` - one line per check, `FAIL` lines
   say what to fix.
4. **Start it**, then open <http://127.0.0.1:3200/> on the same machine.

It listens on 127.0.0.1 only. Do not open it to the network without TLS in
front: the login cookie is not `Secure`.

| platform | env file | service |
|---|---|---|
| Linux (packages, `install.sh --system`) | `/etc/glpi-inv/env` | `systemctl … glpi-inv` |
| Linux (`install.sh --user`) | `~/.config/glpi-inv/env` | `systemctl --user … glpi-inv` |
| NixOS | `/etc/glpi-inv/env` (module) | `services.glpi-inv` |
| Windows | `C:\ProgramData\glpi-inv\env` | `sc.exe … glpi-inv` |

The env file holds credentials. On Linux glpi-inv refuses to start if it is
readable by every user; on Windows the installer restricts the folder to
administrators and the service.

## GLPI's side, once

glpi-inv reads GLPI through its API: in GLPI, enable the API, create an
OAuth client, and give glpi-inv a GLPI user with a read-only profile.
[oauth-setup.md](oauth-setup.md) has the steps.

Optionally, glpi-inv reads GLPI's MariaDB directly for what the API does not
show (refused inventory submissions, history). Create its own account with
the SQL from `glpi-inv print-db-sql` - review it, set the password, run it
as a MariaDB admin; glpi-inv never runs it itself.

## Debian, Ubuntu

```sh
sudo apt install ./glpi-inv_0.1.0-1_amd64.deb
sudoedit /etc/glpi-inv/env
sudo -u glpi-inv glpi-inv check-config --config /etc/glpi-inv/env
sudo systemctl enable --now glpi-inv
```

Remove: `sudo apt remove glpi-inv` keeps `/etc/glpi-inv`; `apt purge` deletes it.

## Fedora, openSUSE

```sh
sudo rpm -i glpi-inv-0.1.0-1.x86_64.rpm        # Fedora 45: add --nosignature (see below)
sudoedit /etc/glpi-inv/env
sudo -u glpi-inv glpi-inv check-config --config /etc/glpi-inv/env
sudo systemctl enable --now glpi-inv
```

The `.rpm` is **not signed yet**. Fedora 45 refuses unsigned packages unless
told `--nosignature`; openSUSE warns and installs. Signed packages are
planned.

Remove: `sudo rpm -e glpi-inv` - an edited env file is kept as
`/etc/glpi-inv/env.rpmsave`.

## Arch

```sh
sudo pacman -U glpi-inv-0.1.0-1-x86_64.pkg.tar.zst
```

or build it yourself from the release tarball with the `PKGBUILD`
(`makepkg -si` in a directory with the PKGBUILD, `glpi-inv.install` and the
tarball). Then the same three steps as Debian.

## Any other Linux: the tarball

```sh
tar xzf glpi-inv-0.1.0-x86_64-linux.tar.gz
cd glpi-inv-0.1.0-x86_64-linux
sudo ./install.sh --system         # or, without root: ./install.sh --user
```

It prints the next steps. Running it again with a newer tarball upgrades;
`--uninstall` (with the same `--system`/`--user`) removes exactly what it
installed and keeps the env file.

## NixOS

glpi-inv is a flake input plus a NixOS module. In `/etc/nixos/flake.nix`,
add the input and put the module in the list of modules - this is the
complete minimal shape; with an existing flake, add the two marked lines:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    # added:
    glpi-inv.url = "github:PieterdenEngelse/GLPI";
  };

  outputs = { nixpkgs, glpi-inv, ... }: {
    nixosConfigurations.your-hostname = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        glpi-inv.nixosModules.default      # added: brings services.glpi-inv
      ];
    };
  };
}
```

(If your flake passes its inputs to modules with `specialArgs = { inherit
inputs; };`, you can instead write `imports = [
inputs.glpi-inv.nixosModules.default ];` in any module. Writing
`glpi-inv.nixosModules.default` in a module without either fails with
"undefined variable 'glpi-inv'".)

Then in `configuration.nix`:

```nix
services.glpi-inv = {
  enable = true;
  settings.GLPI_URL = "http://localhost:8080";   # non-secret settings only
};
```

and `sudo nixos-rebuild switch`. The first rebuild **compiles glpi-inv from
source** (Rust and the web UI; several minutes) - there is
no binary cache for it yet.

The service is installed but not started: until `/etc/glpi-inv/env`
exists, systemd skips it (`systemctl status glpi-inv` says the condition
was not met) - nothing has failed. Create the file (the module has made
`/etc/glpi-inv` already), check it, and start the service:

```sh
glpi-inv print-env-template | sudo tee /etc/glpi-inv/env >/dev/null
sudo chmod 0640 /etc/glpi-inv/env && sudo chgrp glpi-inv /etc/glpi-inv/env
sudoedit /etc/glpi-inv/env           # fill in the four GLPI_* credential lines
sudo -u glpi-inv glpi-inv check-config
sudo systemctl start glpi-inv
```

Then open <http://127.0.0.1:3200/>. From now on it starts at every boot.
`check-config` run like this checks exactly what the service runs,
`settings` included.

Credentials go in that file, never in `settings`: settings are copied into
the world-readable Nix store, and the module refuses credential keys there.
For a per-user service instead, use `homeManagerModules.default` (Home
Manager).

## Windows

1. Run `glpi-inv-x64.msi`. It is unsigned by choice (no trusted
   code-signing certificate), so SmartScreen warns ("More info" > "Run
   anyway"); with Smart App Control on, Windows may refuse it.
   The wizard's feature page has a
   **GLPI server** box, ticked by default: it also installs GLPI 12 with
   PHP 8.4, MariaDB 11.8 and nginx at http://localhost:8080/ (downloaded
   during setup, about 270 MB, each checked against a pinned sha256 in
   `dist/windows/glpi-server/glpi-server.json`), and fills in the env file
   below. The GLPI login `glpi` gets a random password, kept with the other
   generated ones in `C:\ProgramData\GLPI\credentials.txt` (Administrators
   only). Uninstalling keeps `C:\ProgramData\GLPI` (database and files).
   Untick it to use a GLPI elsewhere; silently: `msiexec /i … ADDLOCAL=Main`.
2. Without the GLPI server feature: edit `C:\ProgramData\glpi-inv\env` as
   Administrator (Notepad is fine).
3. `& "C:\Program Files\glpi-inv\glpi-inv.exe" check-config`
4. `sc.exe start glpi-inv`, then the Start-menu link "glpi-inv dashboard".
   For start at boot: `sc.exe config glpi-inv start= auto`.

Without the MSI: unzip, then as Administrator `glpi-inv.exe install-service`.
Logs: `C:\ProgramData\glpi-inv\logs\`. Uninstalling keeps
`C:\ProgramData\glpi-inv` (your settings and the logs).

**Status:** the Windows build is tested under Wine, not yet on Windows
itself - [windows-checklist.md](windows-checklist.md) is that test.

## Upgrading

Install the newer package the same way. The env file is never replaced, the
service restarts if it was running, and Linux upgrades run `check-config`
and show the result. If the history sampler is on, its database tables are
migrated at the next start (or by `glpi-inv migrate`).

## Backing up and removing

[backup-restore.md](backup-restore.md): what to back up (the env file, and
the `glpi_inv` schema if it exists), how to remove and restore glpi-inv, and
how to test a restore without removing anything.

## Checking downloads

Each release has a `SHA256SUMS` file: `sha256sum -c SHA256SUMS` on Linux,
`Get-FileHash <file>` on Windows.
