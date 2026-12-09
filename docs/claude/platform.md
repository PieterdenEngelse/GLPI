# Host-coupled routes and the Windows build (added 2026-12-09)

Installer plan, phase 1: `~/docs/gl-installer-plan.md`.

Most of glpi-inv talks to GLPI and MariaDB over the network and runs on any
OS. Some routes reach into the host. Each of those asks
`backend/src/platform.rs` first, and a host without the capability answers
**501** `{"error": <sentence>, "unavailable": <capability>}`. The frontend
turns that into `ApiError::Unavailable`, which `FetchError` shows as a blue
"Not available on this host" box, not red and not an empty list.

| capability | detected by | routes |
|---|---|---|
| `systemd_user` | `/run/systemd/system` + `$XDG_RUNTIME_DIR/systemd` | `/api/service/*`, `/api/heidi/testdb` |
| `systemd` | `/run/systemd/system` | `/api/db/restart`, `/api/db/copy-test` |
| `nix_os` | `/etc/NIXOS` + `/run/current-system` | `/api/php/ini` (GET), every tuning write: `/api/php/ini/{name}`, `/api/php/pools/{name}`, `/api/logout/{name}`, `/api/nginx/tuning/{name}` |
| `procfs` | `/proc/self`, Linux only | `/api/php/pools` (GET), `/api/nginx`, `/api/nginx/proxy` |

All four are false off Linux. `/api/health` carries the detected `platform`.

**Adding a route that runs a command, reads `/proc`, or writes outside the
database:** gate it here, with an existing capability or a new one (enum
variant, detection fact, sentence, test). Never let it fail as whatever the
missing piece happens to produce.

Not gated, deliberately: the GET of `/api/nginx/tuning` and `/api/logout`
(they show file state and say when nothing is configured).

`/api/nginx` IS gated although its GLPI-timing half works anywhere:
`nginx::process_facts` answers `running: false` when `/proc` is missing,
which would report nginx as down on a host that simply cannot look.

## The Windows build

`just build-windows` - fenix toolchain + mingw from the `windows` dev shell,
into `target/win`. It is a compile check today; nothing ships it yet
(phase 7 of the plan).
