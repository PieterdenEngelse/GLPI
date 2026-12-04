# SQL reports

A saved, read-only SELECT that GLPI shows under Tools > Reports.

- **Stored** in `glpi_plugin_swcat_sqlreports` (the swcat plugin's own table).
  The plugin creates it: on install, or on the first GLPI request after the
  plugin update reaches an existing install (`plugin_swcat_saved_sql_reports`),
  so the plugin never passes through GLPI's "to update" state.
- **Rendered** by `glpi-plugins/swcat/report/sql.php` + `templates/sql.html.twig`;
  one Tools > Reports entry per active row, built in `plugin_init_swcat()`.
- **Written** from glpi-inv's Reports page, `backend/src/glpi/sql_reports.rs`,
  behind `GLPI_INV_SQL_REPORT_WRITES`. Saving test-runs the query first and
  refuses one that would only show an error in GLPI.

## Last run

After every run in GLPI, `report/sql.php` calls `swcat_sql_record_run()`,
which writes `last_run` (GLPI's session clock), `last_ms`, `last_rows` or
`last_error` into the report's row - after the read-only transaction has been
rolled back, into the plugin's own table. An older table gains the columns on
the first GLPI request after the update (`swcat_sql_ensure_table`). glpi-inv
shows them in its list ("never" until someone opens the report), and reads a
table without them as "never run" rather than failing. Previews in glpi-inv
are not runs and are not recorded.

## The graphical builder

Above the SQL box on `/reports`: pick a table, add linked tables (joins follow
the schema map's links, LEFT JOIN), tick columns (value / count / count
distinct / sum / avg / min / max, with a heading), add conditions (=, <>, <,
>, <=, >=, contains, starts/ends with, one of, empty, not empty), sort and a
row limit; grouping is automatic once an aggregate is used. The backend writes
the SQL (`backend/src/glpi/sql_builder.rs`, `POST /api/sql-reports/build`):
every table, column and join is checked against the live catalogue,
identifiers are backtick-quoted, values are escaped literals (numbers stay
numbers), and the trash/template exclusion of a joined table goes in its ON
clause so the LEFT JOIN keeps its rows. "Empty" depends on the column type,
because in MariaDB `'abc' = 0` is TRUE. The result still passes `check` and
the read-only preview like hand-written SQL. Fuzzed on 2026-12-03 with 400
random specs against the test copy: all built, 399 ran, one hit what was
then a 10 s limit (a log table joined to itself twice).

## Read-only, and why two layers

The query runs in GLPI as GLPI's account, which owns every GLPI table; the
preview runs as this app's account, which holds every privilege, FILE
included. Both run it the same way:

1. **Statement check** (`swcat_sql_check` in `inc/sql_report.php`, `check` in
   `sql_reports.rs` - same rules, same messages, change together): one
   statement, starting with SELECT or WITH after comments; no `INTO`,
   `FOR UPDATE`, `LOCK IN SHARE MODE`, `LOAD_FILE(`, or `/*! */` executable
   comment.
2. **`START TRANSACTION READ ONLY` … ROLLBACK**, and a row cap (5000 in GLPI,
   200 in the preview).

**No runtime limit**, by choice (2026-12-03), in GLPI and in the preview: a
report runs as long as its query takes, and a slow but correct one can still
be saved. PHP's `max_execution_time` (600 s here) does not count database
waits on Linux, and nginx answers 504 after its `fastcgi_read_timeout` (60 s
default) while PHP and the query carry on - a runaway report holds a PHP
worker and the database until it ends or is KILLed in MariaDB. To match,
`fastcgi_read_timeout` was raised to `3600s` (2026-12-03) through glpi-inv's
nginx tuning page, in `/etc/nixos/nginx-tuning.nix` - applied by the next
NixOS rebuild - so a report has an hour before nginx gives up on it. And
PHP-FPM's `request_terminate_timeout = 3600s` (pool `glpi` in `glpi.nix`)
ends any GLPI request after an hour and frees its worker - without it a stuck
request held one of the 32 workers for ever. So a SQL report is capped at an
hour in practice. The MariaDB query can outlive the killed worker until the
server next writes to the closed connection.

Measured on this server, 2026-12-03: `CREATE TABLE` **succeeds** inside a
READ ONLY transaction (DDL commits implicitly), so layer 1 is what stops DDL.
A stored function that INSERTs is stopped by layer 2 (ERROR 1792). Both were
tested against a scratch database on the test server, and the PHP and Rust
checks agreed on all 20 cases.

The rows are **not** filtered by entity or profile; the report page says so.

**At most 200 reports** (`MAX_REPORTS` / `SWCAT_SQL_MAX_REPORTS`), the same
ceiling as structured definitions: `plugin_init_swcat()` reads the table on
every GLPI request. glpi-inv refuses a 201st (editing is still allowed), and
the plugin reads at most 200 rows for the menu whatever the table holds.

---

Part of the guidance in [CLAUDE.md](../../CLAUDE.md).
