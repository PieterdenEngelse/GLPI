<?php

/**
 * SQL reports: a saved SELECT, run and rendered as a table.
 *
 * Reports are rows in `glpi_plugin_swcat_sqlreports`, written from glpi-inv.
 * report/sql.php renders any of them; plugin_init_swcat() gives each active
 * row its own Tools > Reports entry. Adding one needs no file and no rebuild.
 *
 * READ-ONLY IS ENFORCED HERE, not only where reports are saved, because this
 * is where the query runs - as GLPI's own database account, which owns every
 * GLPI table. Two layers, and both are needed:
 *
 *   1. swcat_sql_check(): one statement, starting with SELECT or WITH, with
 *      no INTO, locking clause, LOAD_FILE or executable comment. This is the
 *      guard against DDL: a CREATE/DROP/ALTER commits implicitly and runs
 *      even inside a READ ONLY transaction (measured on this server).
 *   2. START TRANSACTION READ ONLY ... ROLLBACK, which refuses any write a
 *      SELECT could still reach - a stored function, for instance - with
 *      ERROR 1792. Plus a row cap.
 *
 * NO RUNTIME LIMIT, by choice (2026-12-03): a report runs as long as its
 * query takes. Note what that means here - PHP's max_execution_time does not
 * count time spent waiting on the database (Linux), and nginx gives up after
 * its fastcgi_read_timeout (60 s by default) with a 504 while PHP and the
 * query carry on. A runaway report holds a PHP worker and the database until
 * it finishes or is KILLed in MariaDB.
 *
 * The same rules are in glpi-inv (backend/src/glpi/sql_reports.rs), which
 * checks a query before saving it. Change the two together.
 *
 * No GLPI entity or profile filtering applies to the result: it is SQL, not
 * GLPI's search. The report page says so.
 */

const SWCAT_SQL_TABLE    = 'glpi_plugin_swcat_sqlreports';
const SWCAT_SQL_MAX_ROWS = 5000;
// The menu is built from this table on every GLPI request, so it is read at
// most this many rows - the same ceiling as the structured definitions, and
// glpi-inv refuses to save past it (MAX_REPORTS in sql_reports.rs).
const SWCAT_SQL_MAX_REPORTS = 200;

// The latest run in GLPI, written after every run by swcat_sql_record_run().
// Also in the CREATE TABLE below; added to an older table by ensure_table.
const SWCAT_SQL_RUN_COLUMNS = [
    'last_run'   => "timestamp NULL DEFAULT NULL COMMENT 'last run in GLPI'",
    'last_ms'    => 'int unsigned DEFAULT NULL',
    'last_rows'  => 'int unsigned DEFAULT NULL',
    'last_error' => 'text DEFAULT NULL',
];

/**
 * The query as it will run: trimmed, one trailing semicolon removed.
 */
function swcat_sql_normalize(string $sql): string
{
    $sql = trim($sql);
    if (str_ends_with($sql, ';')) {
        $sql = rtrim(substr($sql, 0, -1));
    }
    return $sql;
}

/**
 * Why a query may not run, or null when it may.
 */
function swcat_sql_check(string $sql): ?string
{
    $sql = swcat_sql_normalize($sql);
    if ($sql === '') {
        return 'The query is empty.';
    }
    if (strlen($sql) > 20000) {
        return 'The query is longer than 20000 characters.';
    }
    if (str_contains($sql, ';')) {
        return 'Only one statement is allowed: remove every ";" except a final one.';
    }
    if (preg_match('~/\*[!M]~', $sql)) {
        return 'Executable comments (/*! ... */) are not allowed.';
    }
    // The first word after any leading comments.
    $head = preg_replace('~^(\s+|--[^\n]*(\n|$)|#[^\n]*(\n|$)|/\*.*?\*/)*~s', '', $sql);
    if (!preg_match('~^(select|with)\b~i', $head)) {
        return 'Only a SELECT (or WITH ... SELECT) is allowed.';
    }
    $forbidden = [
        '~\binto\b~i'                    => 'INTO is not allowed (no SELECT ... INTO OUTFILE, DUMPFILE or variables).',
        '~\bfor\s+update\b~i'            => 'FOR UPDATE is not allowed: a report must not lock rows.',
        '~\block\s+in\s+share\s+mode\b~i' => 'LOCK IN SHARE MODE is not allowed: a report must not lock rows.',
        '~\bload_file\s*\(~i'            => 'LOAD_FILE() is not allowed.',
    ];
    foreach ($forbidden as $re => $why) {
        if (preg_match($re, $sql)) {
            return $why;
        }
    }
    return null;
}

/**
 * Runs a checked query read-only.
 *
 * @return array{columns: string[], rows: array<int, array<int, ?string>>, truncated: bool, ms: int}|array{error: string}
 */
function swcat_sql_run($DB, string $sql): array
{
    $why = swcat_sql_check($sql);
    if ($why !== null) {
        return ['error' => $why];
    }
    $sql = swcat_sql_normalize($sql);

    $started = microtime(true);
    $out = ['columns' => [], 'rows' => [], 'truncated' => false, 'ms' => 0];
    try {
        $DB->doQuery('START TRANSACTION READ ONLY');
        try {
            $res = $DB->doQuery($sql);
            if (!($res instanceof mysqli_result)) {
                return ['error' => 'The query returned no rows to show.'];
            }
            foreach ($res->fetch_fields() as $f) {
                $out['columns'][] = $f->name;
            }
            while (($row = $res->fetch_row()) !== null) {
                if (count($out['rows']) >= SWCAT_SQL_MAX_ROWS) {
                    $out['truncated'] = true;
                    break;
                }
                $out['rows'][] = array_map(static fn($v) => $v === null ? null : (string) $v, $row);
            }
            $res->free();
        } finally {
            $DB->doQuery('ROLLBACK');
        }
    } catch (\Throwable $e) {
        return ['error' => $e->getMessage()];
    }
    $out['ms'] = (int) round((microtime(true) - $started) * 1000);
    return $out;
}

/**
 * Creates the definitions table if it is missing.
 *
 * Called from plugin_swcat_install() for a fresh install, and from
 * plugin_swcat_saved_sql_reports() so that an install that predates SQL
 * reports gains the table on its first request after the plugin update,
 * without the plugin having to go through GLPI's "to update" state (which
 * would switch off the existing reports and dashboard card until an admin
 * clicked Upgrade).
 */
function swcat_sql_ensure_table($DB): void
{
    if ($DB->tableExists(SWCAT_SQL_TABLE)) {
        // A table from before last-run tracking: add the columns once.
        foreach (SWCAT_SQL_RUN_COLUMNS as $col => $def) {
            if (!$DB->fieldExists(SWCAT_SQL_TABLE, $col)) {
                $DB->doQuery("ALTER TABLE `" . SWCAT_SQL_TABLE . "` ADD COLUMN `$col` $def");
            }
        }
        return;
    }
    $DB->doQuery(
        "CREATE TABLE IF NOT EXISTS `" . SWCAT_SQL_TABLE . "` (
            `id`            int unsigned  NOT NULL AUTO_INCREMENT,
            `name`          varchar(255)  NOT NULL,
            `query`         mediumtext    NOT NULL COMMENT 'one read-only SELECT',
            `comment`       text          DEFAULT NULL,
            `is_active`     tinyint       NOT NULL DEFAULT 1,
            `last_run`      timestamp     NULL DEFAULT NULL COMMENT 'last run in GLPI',
            `last_ms`       int unsigned  DEFAULT NULL,
            `last_rows`     int unsigned  DEFAULT NULL,
            `last_error`    text          DEFAULT NULL,
            `date_creation` timestamp     NULL DEFAULT NULL,
            `date_mod`      timestamp     NULL DEFAULT NULL,
            PRIMARY KEY (`id`),
            KEY `name` (`name`),
            KEY `is_active` (`is_active`)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC"
    );
}

/**
 * Records a run: when, how long, how many rows, or the error.
 *
 * Written AFTER the read-only transaction has been rolled back, into the
 * plugin's own table - never a table GLPI manages. A failure here never
 * stops the report from showing.
 */
function swcat_sql_record_run($DB, int $id, array $result): void
{
    try {
        $DB->update(SWCAT_SQL_TABLE, [
            // GLPI's own clock for the session, as its other timestamps use.
            'last_run'   => (class_exists('Session') ? Session::getCurrentTime() : null) ?? date('Y-m-d H:i:s'),
            'last_ms'    => isset($result['error']) ? null : (int) ($result['ms'] ?? 0),
            'last_rows'  => isset($result['error']) ? null : count($result['rows'] ?? []),
            'last_error' => isset($result['error']) ? mb_substr((string) $result['error'], 0, 2000) : null,
        ], ['id' => $id]);
    } catch (\Throwable $e) {
        // The report already ran; losing its timestamp is not worth an error page.
    }
}
