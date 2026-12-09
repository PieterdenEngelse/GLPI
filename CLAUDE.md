# CLAUDE.md

Guidance for Claude Code working in this repository.

## What this is

**glpi-inv** answers one question GLPI itself cannot: *which inventory agents
have stopped reporting?* GLPI's asset list shows the computer an agent created
and goes on showing it forever, looking healthy, long after the agent went
quiet. Nothing in GLPI has a notion of an agent being overdue.

Layout follows `~/Projects/RERAG` — workspace with `backend/`,
`frontend/fro/`, `tools/`, plus `systemd/`, `scripts/`, `docs/`, and a
`Justfile` as the one definition of every command. The *stack* deliberately
differs: **axum, not actix-web**, matching the GLPI engine and nixdash so
there is one HTTP idiom across these services.

## Build and run

**There is no system-wide Rust on this machine** — `rustc`, `cargo`, `gcc` and
the rest were removed from `environment.systemPackages`. Everything goes
through the dev shell:

```sh
nix develop --command just --list
```

| recipe | what | cost |
|---|---|---|
| `just build` | backend only | seconds after the first |
| `just gate` | fmt check + tests | seconds |
| `just gate-rust` | the above plus clippy | slower |
| `just build-frontend` | wasm bundle via dx | ~7 min cold |
| `just dev-frontend` | dx dev server, hot reload | — |
| `just run` | run the backend | — |
| `just probe <path>` | hit GLPI's API directly | — |

Release packages, UI embedded (`embed-ui`): `nix build .#glpi-inv-static`
(Linux, static musl) and `.#glpi-inv-windows`; `.#glpi-inv-ui` is the wasm
bundle they embed. The flake sees only files git knows - `git add -N` a new
source file - and the vendor hash moves with `Cargo.lock`
(`toolchain-pins.md`). Installed files: `dist/files.toml`, rendered by
`just dist-gen`. Linux packages: `just dist-linux` (.deb, .rpm,
Arch, tarball + install.sh, PKGBUILD into `dist/out/`), tested on five
distros by `just test-install` (rootless podman, ~15 min). Windows: `just dist-windows` (MSI + zip, built on Linux with wixl),
`just test-windows` (Wine smoke test), `just lint-windows`;
`docs/windows-checklist.md` is the test on real Windows. Modules for other hosts: `nixosModules.default` and
`homeManagerModules.default` (`nix/`), tested by `just check-modules`.

The binary also has installer subcommands (`backend/src/cli.rs`):
`check-config`, `migrate`, `print-env-template`, `print-db-sql`, `--version`.
`check-config` is the first thing to run after touching the env file.

`cargo build` at the root builds **only** the backend (`default-members`).
The frontend is a wasm target; building it as part of a host-target workspace
build tries to link wasm into a native binary.

## Rules, in force whether or not the file behind them was read

- **v2.3 first, then v1, then SQL.** Never v1 for what v2.3 answers, never SQL
  for what either answers. A direct read bypasses entity permissions, so never
  present one as though it had been filtered.
- **Never write a table GLPI manages** — its history, entity scoping and
  derived state all break invisibly. Go through the API or GLPI's own code.
  Tables it does not manage (`glpi_plugin_*`, this app's `glpi_inv`) are fair
  game.
- **Each write path gets its own new `GLPI_INV_*` flag**, off by default.
  Never widen an existing one. Since 2026-12-09 that includes the `glpi_inv`
  sampler (`GLPI_INV_SAMPLER`), which until then had no flag.
- **Every setting is registered in `backend/src/settings.rs`** and read
  through `settings::var`. A test fails on a stray `env::var("GLPI…")`; the
  installers' env template is generated from the registry.
- **Every change to `glpi_inv`'s tables is a numbered migration** in
  `backend/src/glpi/migrate.rs`, appended, never edited. No `CREATE TABLE`
  anywhere else: `rule_log.rs` used to create its table on every read.
- **Never judge a capability by what the code uses today.** This app is still
  being built; auditing by present usage has been wrong twice.
- **Verify against the GLPI source or this install, never from memory.**

## Changing the app without breaking the installers

Installers put a binary and a service definition on disk and call the
binary; they know nothing about settings, schema or features. Keep it that
way - each kind of change has exactly one place to go:

| change | where it goes | installer work |
|---|---|---|
| new page or API route | the code | none |
| new setting or write flag | one entry in `backend/src/settings.rs` (flags off by default) | none - the env template is generated from it |
| setting renamed | `renamed_from` on its entry | none |
| feature that needs systemd, `/proc`, NixOS | a capability in `backend/src/platform.rs` | none |
| new `glpi_inv` table or column | a new migration in `backend/src/glpi/migrate.rs` | none |
| new installed file | one `[[file]]` in `dist/files.toml` | none - `just dist-gen` renders every format |
| new service behaviour (start type, account, hardening) | `dist/linux/*.service`, `nix/`, `backend/src/winsvc.rs` | the installer, genuinely |

Before a release: `just gate-rust`, `just lint-windows`, `just
check-modules`, `just test-install`, `just test-windows`, then `just dist`
(builds from a commit into `dist/releases/`). The upgrade tests install the
newest kept release first, so a release is tested as an upgrade of the last
one.

## Where the rest lives

Read the file named before working on its area; each is self-contained.

| file in `docs/claude/` | read it before |
|---|---|
| `toolchain-pins.md` | touching `flake.nix`, `dioxus`, `dx`, `wasm-bindgen` |
| `db-access.md` | any direct SQL, or what the GLPI API cannot give |
| `two-apis.md` | adding an endpoint, or picking v2.3 vs v1 |
| `writes.md` | every write path and its flag; the `glpi_inv` sampler |
| `php-tuning.md` | session expiry, php.ini, the Logout tile |
| `mariadb-variables.md` | the variables pages, `hazard`, the init file |
| `db-restart.md` | `scripts/db-restart.sh`, `backend/src/db_restart.rs` |
| `test-db-copy.md` | `scripts/db-copy-test.sh`, `backend/src/db_copy.rs`, the test database |
| `sql-reports.md` | the SQL reports: swcat `report/sql.php`, `glpi::sql_reports`, the read-only rules |
| `engine-page.md` | before even considering a storage-engine page or write |
| `login.md` | `backend/src/auth.rs`, the login screen, the `GLPI_INV_LDAP_*` settings |
| `platform.md` | any route that runs a command, reads `/proc`, or touches `/etc/nixos`; the Windows build |

Reference docs, not guidance: `docs/gl-rights.md` (endpoint-to-right mapping
and fifteen traps), `docs/gl-db-api.md` (what a DB account does not buy),
`~/docs/gl-win-install.md` (restart and validation, per OS).

## Conventions

- **Field names mirror GLPI's schema exactly** (`deviceid`, not `device_id`),
  so this code can be diffed against the GLPI source. Do not prettify them.
- **An unreachable upstream must never render as an empty list.** An empty
  agent list and a broken connection mean opposite things; the frontend has
  distinct states for both, and the backend returns 502 with GLPI's own
  message rather than swallowing it.
- **Timestamps from GLPI are local time with no offset.** Parsing them as UTC
  shifts every reading by the machine's offset and silently mislabels a whole
  fleet. There is a test for this.
- **Staleness defaults to 26 hours, not 24.** The agent timer runs daily with
  a `RandomizedDelaySec`, so 24 flags healthy machines whose run drifted.
- **Credentials come from the environment only.** Never a file in the repo,
  never anything Nix copies — store paths are world-readable, so a secret in
  a derivation is exposed locally before anything is ever pushed.
- The frontend's `AgentStatus` **duplicates** the backend's deliberately
  (RERAG's layout has no shared crate). Every field is `Option` so a drifting
  backend degrades to a blank cell rather than a failed parse. Change the two
  together.
