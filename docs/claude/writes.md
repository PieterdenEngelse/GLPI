# What this app writes

Nothing until 2026-11-15. Every write path, and the flag that gates it:

- `POST /api/mariadb/innodb/{name}` — `GLPI_INV_INNODB_WRITES` —
  see `mariadb-variables.md`
- `POST /api/db/restart`, running `scripts/db-restart.sh` —
  `GLPI_INV_DB_RESTART` — see `db-restart.md`
- `POST /api/mariadb/variables/{name}` and `…/persist` —
  `GLPI_INV_VARIABLE_WRITES` — see `mariadb-variables.md`
- the `glpi_inv` schema and its sampler — `GLPI_INV_SAMPLER` (since
  2026-12-09; before that no flag) — see below
- the php.ini tuning file — `GLPI_INV_PHP_WRITES` — see `php-tuning.md`
- `POST /api/php/ini/{name}`, any other php.ini setting, into that same
  file — `GLPI_INV_PHP_INI_WRITES` (2026-12-03) — see `php-tuning.md`. Its
  own flag so that enabling the Logout tile does not also allow
  `memory_limit` or `disable_functions`; each writer refuses the other's
  keys (`TuningFile::set` / `set_ini`).
- `POST /api/php/pools/{name}`, PHP-FPM pool settings (pm.*, request
  timeouts, slowlog, status path), into that same file as
  `lib.mkForce` overrides of glpi.nix — `GLPI_INV_FPM_WRITES` (2026-12-03) —
  see `php-tuning.md`. Its own flag: how many requests GLPI serves at once
  was granted by neither php.ini flag.
- `POST/PUT/DELETE /api/sql-reports…` — `GLPI_INV_SQL_REPORT_WRITES` — rows
  in the swcat plugin's own `glpi_plugin_swcat_sqlreports`; see
  `sql-reports.md`. Preview (`POST /api/sql-reports/preview`) writes nothing
  and has no flag.
- `POST /api/db/copy-test`, running `scripts/db-copy-test.sh` —
  `GLPI_INV_TEST_DB_COPY` — see `test-db-copy.md`. Writes the TEST MariaDB
  (port 3307) only; GLPI's server is read once by `mariadb-dump`.

- `POST /api/reports`, `PUT /api/reports/{id}`, `DELETE /api/reports/{id}` —
  `GLPI_INV_REPORT_WRITES` — rows in the swcat plugin's own
  `glpi_plugin_swcat_reports`, nothing else (`backend/src/glpi/reports.rs`).
  The PUT (edit in place) was added 2026-12-03 under the same flag, by
  pde's decision: an edit writes nothing that delete-then-create could not
  already write, so it is not a widening. What it adds is keeping the id,
  and with it the GLPI menu entry and links to the report.

- `POST /api/rules/runner/stale-agent/apply` — `GLPI_INV_RULE_RUNNER_WRITES`
  (2026-12-04) — **the first write into GLPI's own asset data.** Sets the
  Status of computers whose agent has been silent for
  `GLPI_INV_RULE_STALE_AGENT_DAYS` days (default 7) to
  `GLPI_INV_RULE_STALE_AGENT_STATE` (a `glpi_states` id; unset = cannot
  apply). Through the v2.3 API only (`Glpi::patch`, PATCH
  `Assets/Computer/{id}`), never SQL, so GLPI's own `update()` runs and the
  change is in the computer's history under this app's GLPI user. The apply
  re-plans from fresh GLPI data and skips computers already in the target
  status. The dry run (`GET /api/rules/runner/stale-agent`) writes nothing
  and has no flag. Code: `backend/src/glpi/rule_runner.rs`.
- `glpi_inv.rule_actions` — **no flag of its own** (2026-12-04). One row per
  change the rule runner attempts (rule, item, field, old and new value with
  ids, ok, GLPI's error), written by the apply above; read by
  `GET /api/rules/runner/log`. The sampler's reasoning: this app's own
  schema, never `glpi`, and it is written only by an apply that is already
  flagged - a second switch would only allow changes to go unrecorded. The
  table is created on first use, not at startup. A failed log write does not
  block or undo the change (it already happened in GLPI); the apply result
  says `logged: false` and the page shows it. Code:
  `backend/src/glpi/rule_log.rs`.

- **swcat's status-restore hook** (`glpi-plugins/swcat/inc/status_restore.php`,
  2026-12-04) — runs INSIDE GLPI on every Computer update, so its switch is
  not a `GLPI_INV_*` variable but a row in the plugin's own
  `glpi_plugin_swcat_settings`: `restore_status_on_inventory = '1'`; absent
  = off. On an inventory submission (last_inventory_update stamped) of a
  computer in a stale status (`restore_from_states`, else GLPI's
  `stale_agents_status`) it restores the status before it, read from
  `glpi_logs.old_id`; no history row, no change. Through `Computer::update()`
  with `is_dynamic => 1`, never SQL. Any error is caught and logged to
  `files/_log/swcat.log`; an inventory is never interrupted.
- **Field locks — read before any write to an inventoried asset.** An update
  of an `is_dynamic` asset that does not itself pass `is_dynamic` LOCKS every
  field it changed (`CommonDBTM::manageLocks`, CommonDBTM.php:1913), and
  `cleanLockeds` then silently drops every later dynamic update of that field
  - inventory, GLPI's stale-agents task, the restore hook. The rule runner's
  PATCH therefore sends `"is_dynamic": true`, as GLPI's own task does
  (Agent.php:890). Its first version did not; nothing had been applied, and
  `glpi_lockedfields` held no states_id lock when this was fixed.

- `POST /api/service/restart` — `GLPI_INV_SERVICE_RESTART` (2026-12-04) —
  restarts this app's own unit, `systemctl --user --no-block restart
  glpi-inv.service`, from the home page's restart link. It stops the process
  answering, so the restart is scheduled a second after the 202 goes out; the
  page then waits for a new main PID. Status and journal
  (`GET /api/service/status`, `GET /api/service/journal`) only read and have
  no flag. A dev backend's restart link restarts the INSTALLED service, not
  itself; the page says so (`this_process`). Code: `backend/src/service.rs`.

- `POST /api/rules/restore-hook` — `GLPI_INV_SWCAT_SETTINGS_WRITES`
  (2026-12-04) — switches swcat's status-restore hook: two rows
  (`restore_status_on_inventory`, `restore_from_states`) in the plugin's own
  `glpi_plugin_swcat_settings`, nothing else (`backend/src/glpi/swcat_settings.rs`).
  Never creates that table: it is the plugin's, created by its new code on
  install and on the first GLPI request after its code lands, and a missing
  table answers 409.
  `GET` of the same path reads and has no flag.

- **The Trigger maker** (2026-12-21, Admin > Triggers, `backend/src/glpi/triggers.rs`,
  `backend/src/api/triggers.rs`). A trigger is a ROW, never generated PHP:
  `glpi_plugin_swcat_triggers` (itemtype, field, on_event update/add/purge,
  condition, action log/set_field/followup/webhook, is_active), run inside GLPI
  by swcat's `inc/triggers.php` from GLPI's own item hooks, which `setup.php`
  registers per request for every itemtype with an active trigger (GLPI 12
  matches item hooks by exact class, no wildcard: Plugin::doHook). Runs go to
  `glpi_plugin_swcat_trigger_log`. Both tables are the plugin's, made by it on
  the first GLPI request after its code lands; this app never creates them.
  - `POST /api/triggers`, `PATCH`/`DELETE /api/triggers/{id}` -
    `GLPI_INV_TRIGGER_WRITES`: rows in the plugin's two tables, nothing else.
    New triggers are saved switched off.
  - `POST /api/triggers/{id}/test` - `GLPI_INV_TRIGGER_TESTS`, its own flag
    because it changes GLPI data: writes a one-time token (60 s, deleted on
    first use) into `glpi_plugin_swcat_settings`, then calls swcat's
    `front/trigger_test.php`, which GLPI's firewall lets through without a
    login (`Firewall::addPluginStrategyForLegacyScripts`, STRATEGY_NO_CHECK)
    and which checks the token itself. With GLPI's own classes it adds one
    test item, changes the field, checks a log-only copy of the trigger fired,
    and purges the item and the copy - the real action never runs in a test.
  - What the plugin's actions write, at run time, inside GLPI: `set_field`
    through `$item->update()` (with `is_dynamic` for an inventoried asset -
    see Field locks below), `followup` through `ITILFollowup::add()`. Never
    SQL into GLPI's tables.
  - OS-independent: rows plus one HTTP request to GLPI; nothing in
    `platform.rs`. Code lands in GLPI like any swcat change: a NixOS rebuild
    here (`/etc/nixos/glpi-plugins/swcat` is the copy glpi.nix builds from),
    elsewhere copying the plugin folder into GLPI's plugins directory.

All flags are off by default, and a new write path gets a **new** flag rather
than a widening of an existing one. `POST /api/mariadb/engine` and its
`GLPI_INV_ENGINE_WRITES` existed for part of 2026-11-14 — see
[engine-page.md](engine-page.md) before reviving anything of that shape.

## The sampler, and why it now has a flag

**2026-12-09: `GLPI_INV_SAMPLER`, off by default.** The reasoning below held
for one laptop. It does not hold for an installer pointed at someone's
production MariaDB, where a schema, an EVENT and `SET GLOBAL
event_scheduler=ON` appearing on first start is exactly the unasked-for write
the flag rule exists to stop (installer plan 2.6, `~/docs/gl-installer-plan.md`).
Off means: no `ensure_sampler`, no PHP timing task, and the history pages
show `SAMPLER_OFF` instead of reading old rows. The cost the paragraph below
predicted is real and accepted: a fresh install records nothing until
someone sets it. This laptop's env file needs `GLPI_INV_SAMPLER=1`.

The original reasoning, kept for the record:

Landed 2026-11-21. The backend creates `glpi_inv` — its own schema — at
startup, with a
`status_samples` table and a `sample_status` EVENT that snapshots 16
`GLOBAL_STATUS` counters a minute and prunes past 14 days. It also sets
`event_scheduler = ON`, because an event that exists and never fires leaves an
empty table and reports nothing.

The other flags gate changes to something someone else owns — the server's
running configuration, its startup file, its lifecycle — where the blast
radius is the whole install. This creates one schema belonging to this app and
writes rows to it. A flag would also defeat it: off by default leaves every
fresh install with no sampler, which is the thing it exists to fix.

**Nothing here touches `glpi`.** A history table inside GLPI's schema would
have broken that rule for a dashboard's convenience; `glpi::sampler` has a
test asserting the generated SQL never qualifies anything with `glpi.`.

Worth not undoing:

- **It never fails startup.** The account may not hold CREATE, or this may be
  a server the app only reads. Six of the seven pages do not care, so a
  failure is logged and the history panel renders its "nothing is sampling"
  state — already a state it has, and a truthful one.
- **The event is generated from `SAMPLED_COUNTERS`**, not written out beside
  it. The counter list lived in two places for a day — an `IN` list on the
  server and the Rust const — and they drift silently. `StatusHistory::missing`
  reports that drift and is kept for the case it still catches: an event
  edited by hand on the server.
- **`IF NOT EXISTS` on the schema and table, `CREATE OR REPLACE` on the
  event.** Existing samples are never dropped; the event holds no state, only
  a schedule, so replacing it costs nothing and lets a changed counter list
  take effect on the next start without a migration.

---

Part of the guidance in [CLAUDE.md](../../CLAUDE.md).
