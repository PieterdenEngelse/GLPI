# Windows test checklist (installer plan, phase 7)

The MSI and zip are built and smoke-tested on Linux under Wine
(`just test-windows`). Wine has no real service accounts and no real ACLs,
so the things below can only be checked on Windows itself - the dual-boot
Windows 11 on this laptop. Copy `dist/out/glpi-inv-<v>-x64.msi`, the zip,
the `-windows.sha256` file and a `0.1.1` MSI (`just dist-windows 0.1.1`) to
a USB stick or the Windows partition.

Work in an **Administrator** PowerShell unless a step says otherwise. Note
the result of every step; a step that does something else than written is
the finding.

## 0. Before

- [ ] `Get-FileHash glpi-inv-0.1.0-x64.msi` matches the `.sha256` file.
- [ ] The MSI is unsigned by choice, so SmartScreen may warn ("Windows
      protected your PC"). Note exactly what it says. With Smart App Control
      on, Windows may block it outright; that is expected, not a finding.

## 1. Install

- [ ] `msiexec /i glpi-inv-0.1.0-x64.msi /l*v install.log` - completes.
- [ ] `C:\Program Files\glpi-inv\glpi-inv.exe` and `README.md` exist.
- [ ] `C:\ProgramData\glpi-inv\env` exists, `logs\` beside it. The MSI does
      not ship `env`: its custom action (`secure-config`) wrote it from the
      template, so no upgrade or uninstall can ever replace or remove it.
- [ ] Start menu (all users): `glpi-inv\glpi-inv dashboard` exists.
      (Under Wine it landed in the per-user menu - check it is NOT there.)
- [ ] `sc.exe qc glpi-inv`:
  - `BINARY_PATH_NAME` is **quoted**: `"C:\Program Files\glpi-inv\glpi-inv.exe" run-service`.
    Unquoted is a known privilege-escalation hole (Wine's msi wrote it
    unquoted; Windows Installer should quote it).
  - `START_TYPE 3 DEMAND_START`, `SERVICE_START_NAME NT AUTHORITY\LocalService`.
- [ ] `sc.exe query glpi-inv` - STOPPED. The install must not start it.

## 2. The env file is private (secure-config)

- [ ] `icacls C:\ProgramData\glpi-inv` shows ONLY: `NT AUTHORITY\SYSTEM:(OI)(CI)(F)`,
      `BUILTIN\Administrators:(OI)(CI)(F)`, `NT AUTHORITY\LOCAL SERVICE:(OI)(CI)(RX)` -
      no `Users`, no `Authenticated Users`.
- [ ] `icacls C:\ProgramData\glpi-inv\env` - the same, inherited.
- [ ] `icacls C:\ProgramData\glpi-inv\logs` - additionally LOCAL SERVICE `(M)`.
- [ ] As a **non-admin** user: `type C:\ProgramData\glpi-inv\env` is refused
      (Access is denied).

## 3. Configure and run

- [ ] Edit `C:\ProgramData\glpi-inv\env` in Notepad (as Administrator):
      fill the four credential lines with anything. There is no GLPI to
      reach: this laptop is dual-boot, so while Windows runs, NixOS and its
      GLPI are off. That is the test - the page must load and say GLPI is
      unreachable, never show an empty list as if there were no agents.
- [ ] `& "C:\Program Files\glpi-inv\glpi-inv.exe" check-config` - one line
      per check; the env file line names `C:\ProgramData\glpi-inv\env`,
      the two GLPI lines FAIL with a connection error (expected here).
- [ ] `sc.exe start glpi-inv` - RUNNING, and `sc.exe query glpi-inv` shows
      `WIN32_EXIT_CODE 0` (not 1066).
- [ ] The Start-menu link opens http://127.0.0.1:3200/ and the page loads.
- [ ] The Service page / host-specific pages say "Not available on this host",
      not an error and not an empty list.
- [ ] `C:\ProgramData\glpi-inv\logs\glpi-inv.log.<date>` exists and grows.
- [ ] `sc.exe stop glpi-inv` - stops within a few seconds; the log ends
      with `stopped`.
- [ ] Reboot. The service stays stopped (manual start) - or, after
      `sc.exe config glpi-inv start= auto`, starts at boot. With the GLPI
      server feature: glpi-mariadb, glpi-php and glpi-nginx start on their
      own and http://localhost:8080/ answers 200. (Passed 2026-12-10,
      manual start.)

## 4. Upgrade

- [ ] Edit the env file with an editor that saves by writing a NEW file
      (VS Code does; or in PowerShell:
      `(Get-Content env) | Set-Content env.new; Move-Item -Force env.new env`).
      This is the case that made a previous MSI build wipe the credentials:
      Windows Installer would judge such a file unmodified.
- [ ] With the service running: `msiexec /i glpi-inv-0.1.1-x64.msi`.
- [ ] Apps & features lists ONE glpi-inv, version 0.1.1.
- [ ] The env file is unchanged (compare `Get-FileHash` before/after).
- [ ] The service is still registered with the same settings (`sc.exe qc`).

## 5. Uninstall

- [ ] Apps & features > glpi-inv > Uninstall (or `msiexec /x`).
- [ ] `C:\Program Files\glpi-inv` is gone; `sc.exe query glpi-inv` says it
      does not exist.
- [ ] `C:\ProgramData\glpi-inv\env` and `logs\` are KEPT.

## 6. The zip

- [ ] Unzip to e.g. `C:\glpi-inv`. In an Administrator prompt:
      `C:\glpi-inv\glpi-inv.exe install-service` - prints the three steps.
- [ ] `sc.exe qc glpi-inv` points at `C:\glpi-inv\glpi-inv.exe`, quoted.
- [ ] `icacls C:\ProgramData\glpi-inv` - as in section 2.
- [ ] `C:\glpi-inv\glpi-inv.exe uninstall-service` - service gone, ProgramData kept.
- [ ] As a non-admin: `glpi-inv.exe install-service` fails with a message
      saying to run as Administrator.

## 7. GLPI server feature (the wizard's checkbox)

Passed on Windows 11, 2026-12-09, with the v0.1.0 MSI (all points below;
upgrade, repair and Modify run silently with `msiexec /qn`).

Needs internet (about 270 MB) and ports 8080, 3306, 9100-9103 free.

- [ ] Double-click the MSI: the feature page shows "GLPI server" **ticked**,
      under "glpi-inv dashboard", which cannot be unticked.
- [ ] Install. `C:\ProgramData\GLPI\logs\setup.log` ends with `=== done`.
- [ ] `Get-Service glpi-*` - glpi-mariadb, glpi-php, glpi-nginx Running,
      Automatic; `sc.exe qc glpi-php` runs as `NT SERVICE\glpi-php`.
- [ ] http://localhost:8080/ shows GLPI's login; `glpi` with the password in
      `C:\ProgramData\GLPI\credentials.txt` logs in; `tech` does not.
- [ ] `icacls C:\ProgramData\GLPI\credentials.txt` - SYSTEM and Administrators only.
- [ ] `C:\ProgramData\glpi-inv\env` has GLPI_URL, the client id/secret, the
      glpi-inv user and GLPI_DB_URL filled in; `glpi-inv.exe check-config`
      passes the GLPI lines; after `sc.exe start glpi-inv` the agents page is
      an empty list (no agents yet), not an error.
- [ ] GLPI > Setup > General shows time zones usable (setup loaded MariaDB's
      time zone tables from PHP's database and ran `database:enable_timezones`):
      `use_timezones = true` in `C:\ProgramData\GLPI\config\config_db.php`.
- [ ] Repair (Apps & features > Modify > Repair): the GLPI steps run again
      (`database:update`, not install), passwords unchanged, and glpi-inv - if
      it was running - is running afterwards.
- [ ] Upgrade to the 0.1.1 MSI: GLPI services keep running, data unchanged,
      no re-download ("already present"), and glpi-inv running if it was.
- [ ] Modify, untick GLPI server: the three services and `C:\Program Files\GLPI`
      are gone, `C:\ProgramData\GLPI` is kept. Tick it again: GLPI comes back
      with the same data and logins.
- [ ] Uninstall: as above, `C:\ProgramData\GLPI` kept.
- [ ] `msiexec /i … /qn ADDLOCAL=Main` installs the dashboard only.
