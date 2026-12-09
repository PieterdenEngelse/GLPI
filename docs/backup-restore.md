# Backing up, removing and restoring glpi-inv (NixOS)

For an install made with the NixOS module (`services.glpi-inv`, see
[install.md](install.md)). The procedure was rehearsed end to end in a VM -
back up, remove, restore - and came back with the same env file (same
sha256), the same owners and modes, the same `glpi-inv` uid, serving, and
`check-config` passing. Other platforms are at the end.

## What an install consists of

| what | where | in the backup? |
|---|---|---|
| the configuration | your `/etc/nixos` (the flake input and `services.glpi-inv`) | no - it is your config; keep it in git, and NixOS keeps every previous system bootable |
| credentials and settings | `/etc/glpi-inv/env` (0640 `root:glpi-inv`) | **yes** |
| state and log directories | `/var/lib/glpi-inv`, `/var/log/glpi-inv` (empty today; logs go to the journal) | yes, cheap |
| history and the rule log | MariaDB schema `glpi_inv` - only if `GLPI_INV_SAMPLER` was ever on, or a rule was applied | **yes, if it exists** |
| the `glpi-inv` user | declared by the module | no - NixOS recreates it, with the same uid (it remembers uids in `/var/lib/nixos/uid-map`) |

The program itself is in the Nix store and comes back with the configuration.

## Back up

The tarball holds credentials: it goes where only root can read it.

```sh
B=/root/glpi-inv-backup-$(date +%Y%m%d-%H%M).tar.gz
sudo tar -C / -czpf $B etc/glpi-inv var/lib/glpi-inv var/log/glpi-inv
sudo chmod 600 $B
sudo tar -tzvf $B                      # lists env with root/glpi-inv and -rw-r-----
```

The database part, if `glpi_inv` exists (`--events` keeps the sampler's
EVENT; run as an account that can read it):

```sh
sudo mariadb-dump --databases glpi_inv --events --routines | sudo tee /root/glpi_inv-$(date +%Y%m%d-%H%M).sql >/dev/null
sudo chmod 600 /root/glpi_inv-*.sql
```

### Check the backup without touching anything

Unpack into a temporary folder, not `/`, and compare:

```sh
T=$(sudo mktemp -d)
sudo tar -C $T -xzpf $B
sudo diff -r /etc/glpi-inv $T/etc/glpi-inv && echo "contents identical"
sudo stat -c '%a %U:%G %n' /etc/glpi-inv/env $T/etc/glpi-inv/env    # same mode and owner
sudo rm -rf $T
```

If `/etc/nixos` is a git repository, mark the state you can return to:

```sh
sudo git -C /etc/nixos tag glpi-inv-before-removal
```

## Remove

1. In `/etc/nixos`: delete `glpi-inv.nixosModules.default` from the modules,
   the `services.glpi-inv` block, and the `glpi-inv` input.
2. `sudo nixos-rebuild switch` - stops and removes the service; NixOS
   deletes the `glpi-inv` user, since nothing declares it any more.
3. `sudo rm -rf /etc/glpi-inv /var/lib/glpi-inv /var/log/glpi-inv`
4. If you also want the history gone: `DROP DATABASE glpi_inv;` in
   MariaDB. Removing the package never does that for you.

Check: `getent passwd glpi-inv` prints nothing, and
<http://127.0.0.1:3200/> no longer answers.

If the module was added in one git commit, `sudo git -C /etc/nixos revert
--no-commit <that commit>`, rebuild, then commit, does step 1 exactly.

## Restore

1. Put the configuration back: `sudo git -C /etc/nixos revert --no-edit
   <the removal commit>` (or re-add the lines by hand), then
   `sudo nixos-rebuild switch`. This recreates the `glpi-inv` user and
   `/etc/glpi-inv`. The service does not start yet: it waits for its env
   file.
2. Put the files back - over `/`, keeping owners and modes:

   ```sh
   sudo tar -C / -xzpf /root/glpi-inv-backup-<date>.tar.gz
   ```

3. The database, if you dropped it: `sudo mariadb < /root/glpi_inv-<date>.sql`.
   The sampler's EVENT keeps its `DEFINER`, the account that created it. On
   a server without that account the EVENT fails with ERROR 1449 ("definer
   does not exist") - restore onto the same server, or recreate the event by
   starting glpi-inv with `GLPI_INV_SAMPLER=1`.
4. Start and check:

   ```sh
   sudo systemctl start glpi-inv
   sudo -u glpi-inv glpi-inv check-config
   curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:3200/api/health   # 200
   ```

`sudo nixos-rebuild switch --rollback` (or the boot menu) is the quick way
back to the previous system, but it leaves `/etc/nixos` saying otherwise -
the next rebuild would remove glpi-inv again. Restore the configuration
itself, as in step 1.

## Testing the restore without removing anything

A small, real restore on the running system: lose the env file, get it back
from the backup, prove it is the same. The service keeps running meanwhile -
it read the file when it started.

```sh
# 1. back up (as above) and record the file
sudo sha256sum /etc/glpi-inv/env | sudo tee /root/glpi-inv-env.sha256

# 2. the damage
sudo rm /etc/glpi-inv/env

# 3. restore and prove
sudo tar -C / -xzpf "$B"
sudo sha256sum -c /root/glpi-inv-env.sha256           # /etc/glpi-inv/env: OK
sudo stat -c '%a %U:%G %n' /etc/glpi-inv/env           # 640 root:glpi-inv
sudo systemctl restart glpi-inv                         # starts from the restored file
sudo -u glpi-inv glpi-inv check-config
```

The configuration half (revert and rebuild) can be rehearsed without root
in a copy of `/etc/nixos`: copy it, make the removal and then the restore
commits there, build
`.#nixosConfigurations.<host>.config.system.build.toplevel`, and compare
the result with `readlink -f /run/current-system`. The same store path means
the restore gives back exactly the system you run now.

## Other platforms

The same three things matter everywhere - the env file, the `glpi_inv`
schema if it exists, and how the program was installed:

| install | env file | removing it |
|---|---|---|
| `.deb` | `/etc/glpi-inv/env` | `apt remove` keeps it; `apt purge` deletes it |
| `.rpm` | `/etc/glpi-inv/env` | `rpm -e` keeps an edited file as `env.rpmsave` |
| Arch | `/etc/glpi-inv/env` | `pacman -R` keeps an edited file as `env.pacsave` |
| tarball `--system` / `--user` | `/etc/glpi-inv/env` / `~/.config/glpi-inv/env` | `install.sh --uninstall` keeps it |
| Windows | `C:\ProgramData\glpi-inv\env` | uninstalling keeps the whole folder, logs included |

Back up the env file (it holds credentials - keep the copy private) and,
if present, `mariadb-dump --databases glpi_inv --events`. Reinstalling the
same package and putting the file back restores the install.
