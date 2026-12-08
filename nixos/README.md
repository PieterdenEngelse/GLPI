# /etc/nixos
A copy of `/etc/nixos` on the dev machine, the system that runs GLPI for this project. `/etc/nixos` is the real one; refresh this folder with `rm -rf nixos/* && git -C /etc/nixos archive HEAD | tar -x -C nixos`.

System configuration for the `nixos` host (flake output `nixosConfigurations.nixos`).
The user-level desktop setup is a separate repo: `~/.config/home-manager`.

Apply: `sudo nixos-rebuild switch --flake /etc/nixos#nixos`

## No password is stored here

`users.users.pde` has no `hashedPassword` on purpose: this repo is pushed, and a
password hash can be cracked offline. `users.mutableUsers` stays at its default
(`true`), so the password lives only in `/etc/shadow`:

- **Existing machine:** nothing to do. A rebuild never touches the password of
  an account that already exists.
- **Fresh install:** NixOS creates `pde` *locked* (no password). Set one before
  the first reboot, after `nixos-install` (which asks for root's password):

  ```
  sudo nixos-enter --root /mnt -c 'passwd pde'
  ```

  Or on the installed system, logged in as root: `passwd pde`.

Do not put `hashedPassword`, `initialPassword` or `password` back in a tracked
file. If you need it declarative, use `hashedPasswordFile = "/etc/nixos-secrets/pde.hash";`
with that file outside this repo, mode 0600, owned by root.

## Other secrets

None are tracked. `glpi-server-cert.pem` is the public certificate only; its
private key is generated on the machine at activation (see `glpi.nix`).
The MariaDB accounts use unix-socket auth and have no passwords.
