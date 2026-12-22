<?php

/**
 * swcat - adds the "Software by category" dashboard card that GLPI does not
 * register for itself.
 *
 * Grid::getAllDasboardCards() builds its "{Asset} by {Dropdown}" cards from
 * six hardcoded probes (states_id, entities_id, manufacturers_id,
 * locations_id, {Itemtype}Type, {Itemtype}Model), not from a scan of the
 * item's dropdown columns. Software therefore gets cards by entity,
 * manufacturer and location, and never one by category: glpi_softwares does
 * carry softwarecategories_id, but nothing asks for it, and there is no
 * SoftwareType or SoftwareModel class for the two naming-convention
 * fallbacks to find.
 *
 * No provider code lives here because none is needed - see hook.php.
 */

define('PLUGIN_SWCAT_VERSION', '1.0.0');

function plugin_version_swcat()
{
    return [
        'name'         => 'Software by category',
        'version'      => PLUGIN_SWCAT_VERSION,
        'author'       => 'pde',
        'license'      => 'GPLv3+',
        'requirements' => [
            // `max` is exclusive (Plugin::checkGlpiVersion uses `<`), so this
            // loads on any 12.x and refuses from 13.0 onward.
            //
            // Deliberately pinned rather than left open. This plugin leans on
            // two things that are NOT part of GLPI's documented plugin API:
            // $PLUGIN_HOOKS['reports'], which Report::getReports() reads by
            // string with no Hooks constant behind it, and
            // Provider::__callStatic's parsing of multipleNumber<A>By<B>.
            // Either can move in a major release. Without `max` the plugin
            // would load anyway and fail at the point of use - plausibly a
            // fatal on Tools > Reports. With it, GLPI declines to load the
            // plugin and says why.
            //
            // On a major upgrade: raise this, then re-verify both hooks before
            // trusting the card or the report page.
            'glpi' => ['min' => '12.0', 'max' => '13.0'],
        ],
    ];
}

function plugin_init_swcat()
{
    global $PLUGIN_HOOKS;

    $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::DASHBOARD_CARDS]['swcat'] =
        'plugin_swcat_dashboard_cards';

    // Restores a computer's status when its stale agent reports again.
    // Registered always, cheap when off: one cached settings read per request,
    // and only on Computer updates. See inc/status_restore.php.
    $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_UPDATE]['swcat'] = [
        'Computer' => 'plugin_swcat_item_updated',
    ];

    // glpi-inv's triggers (inc/triggers.php): GLPI calls an item hook only for
    // the itemtypes it is registered under (Plugin::doHook matches the class
    // exactly - no wildcard), so register one for every itemtype that has an
    // active trigger, read once per request - the same mechanism as the menu
    // entries below. A new trigger row works on the next request, no rebuild.
    global $DB;
    if (isset($DB) && $DB->connected) {
        require_once __DIR__ . '/inc/triggers.php';
        foreach (array_keys(swcat_triggers_active($DB)) as $itemtype) {
            $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_UPDATE]['swcat'][$itemtype] = 'plugin_swcat_item_updated';
            $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_ADD]['swcat'][$itemtype]    = 'plugin_swcat_item_added';
            $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_PURGE]['swcat'][$itemtype]  = 'plugin_swcat_item_purged';
        }
    }
    // The trigger test page answers glpi-inv without a GLPI login; it checks a
    // one-time token instead (front/trigger_test.php). An older GLPI
    // has no Firewall class: there plugin pages need no such declaration, and
    // an unguarded call would take every GLPI page down.
    if (method_exists('\Glpi\Http\Firewall', 'addPluginStrategyForLegacyScripts')) {
        \Glpi\Http\Firewall::addPluginStrategyForLegacyScripts(
            'swcat',
            '#^/front/trigger_test\.php$#',
            \Glpi\Http\Firewall::STRATEGY_NO_CHECK
        );
    }

    // Adds an entry to Tools > Reports, beside the eight built-ins.
    //
    // The key is the page path relative to this plugin directory, the value is
    // the menu label. Report::getReports() builds the URL as
    // /plugins/swcat/<key>, and Glpi\Http\RequestRouterTrait::getTargetFile()
    // only serves plugin PHP from ^/(ajax|front|report)/ - anything else is
    // reinterpreted as a request into the plugin's /public/. Hence `report/`.
    //
    // Note there is no Hooks constant for this one: Report::getReports() reads
    // $PLUGIN_HOOKS['reports'] by string. Hooks::STATS is a different menu
    // (Assistance > Statistics), not this one.
    $PLUGIN_HOOKS['reports']['swcat'] = [
        'report/cmdb_divider.php' => __('CMDB: Local vs Cloud', 'swcat'),
    ];

    // One menu entry per saved definition. This runs on EVERY request, which
    // is what lets a row inserted in the database appear in the menu with no
    // code change and no rebuild - and is also why the query must stay a
    // single small indexed read.
    //
    // Guarded on tableExists: init also runs before plugin_swcat_install() has
    // created the table, and on a request where the plugin is present but not
    // yet installed an unguarded query is a fatal error on every page.
    foreach (plugin_swcat_saved_reports() as $id => $label) {
        $PLUGIN_HOOKS['reports']['swcat']["report/builder.php?id={$id}"] = $label;
    }

    // And one per saved SQL report - same mechanism, a different renderer.
    // See inc/sql_report.php for how a saved query is kept read-only.
    foreach (plugin_swcat_saved_sql_reports() as $id => $label) {
        $PLUGIN_HOOKS['reports']['swcat']["report/sql.php?id={$id}"] = $label;
    }

    // The settings table, on the first request after the plugin code lands.
    // Without this it appeared only when the restore hook first ran - on the
    // next computer update, often the next nightly inventory - and until then
    // glpi-inv could only say "not installed" about code that was installed.
    // install() creates it too, but this plugin is already installed here.
    plugin_swcat_ensure_settings();
}

/**
 * Creates glpi_plugin_swcat_settings if it is missing. One tableExists()
 * per request when it exists; never throws, so no GLPI page can fail on it.
 */
function plugin_swcat_ensure_settings(): void
{
    /** @var DBmysql $DB */
    global $DB;

    if (!isset($DB) || !$DB->connected) {
        return;
    }
    require_once __DIR__ . '/inc/status_restore.php';
    try {
        swcat_settings_ensure_table($DB);
    require_once __DIR__ . '/inc/triggers.php';
    swcat_triggers_ensure_tables($DB);
    } catch (\Throwable $e) {
        // Same rule as the menu entries above: never take GLPI's pages down.
    }
}

/**
 * Creates the report definitions table.
 *
 * Also mandatory in its own right, even when it has nothing to do:
 * Plugin::install() moves the plugin to NOTACTIVATED only from inside
 * `if ($install_function($params))` (Plugin.php:1247). With no
 * plugin_swcat_install() the attempt reports "Plugin ... has no install
 * function!" at WARNING level and the plugin never leaves the uninstalled
 * state. By contrast plugin_swcat_check_prerequisites and
 * plugin_swcat_check_config are genuinely optional: every call site guards
 * them with function_exists().
 */
function plugin_swcat_install()
{
    /** @var DBmysql $DB */
    global $DB;

    // Report definitions. Reports are DATA here, not code: one parameterised
    // renderer serves every row, and plugin_init_swcat() turns each row into
    // its own Tools > Reports entry. Adding a report therefore needs no file
    // and - on a NixOS host where GLPI lives in a read-only /nix/store - no
    // rebuild.
    //
    // Named `glpi_plugin_swcat_*` deliberately: DatabaseSchemaIntegrityChecker
    // excludes `glpi_plugin_%` from its unknown-table detection in core
    // context, so this never shows up as schema drift.
    //
    // Engine, charset, collation and ROW_FORMAT copied from GLPI's own tables
    // rather than left to server defaults.
    if (!$DB->tableExists('glpi_plugin_swcat_reports')) {
        $DB->doQuery(
            "CREATE TABLE `glpi_plugin_swcat_reports` (
                `id`            int unsigned  NOT NULL AUTO_INCREMENT,
                `name`          varchar(255)  NOT NULL,
                `itemtypes`     text          DEFAULT NULL  COMMENT 'JSON list of CI classes; NULL means all',
                `group_by`      varchar(100)  NOT NULL DEFAULT 'locations_id',
                `rollup`        tinyint       NOT NULL DEFAULT 1 COMMENT 'tree fields: aggregate to the root',
                `filters`       text          DEFAULT NULL  COMMENT 'JSON',
                `relations`     text          DEFAULT NULL  COMMENT 'JSON list of link tables',
                `is_active`     tinyint       NOT NULL DEFAULT 1,
                `date_creation` timestamp     NULL DEFAULT NULL,
                `date_mod`      timestamp     NULL DEFAULT NULL,
                PRIMARY KEY (`id`),
                KEY `name` (`name`),
                KEY `is_active` (`is_active`)
            ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC"
        );
    }

    // SQL reports: saved SELECTs, one renderer (report/sql.php).
    require_once __DIR__ . '/inc/sql_report.php';
    swcat_sql_ensure_table($DB);

    // Settings (the status-restore switch). Also created on first use.
    require_once __DIR__ . '/inc/status_restore.php';
    swcat_settings_ensure_table($DB);

    return true;
}

/**
 * Drops the definitions table. Note this discards every saved report - there
 * is no export, so uninstalling is destructive in a way installing is not.
 */
function plugin_swcat_uninstall()
{
    /** @var DBmysql $DB */
    global $DB;

    if ($DB->tableExists('glpi_plugin_swcat_reports')) {
        $DB->doQuery("DROP TABLE `glpi_plugin_swcat_reports`");
    }
    // Discards every saved SQL report too.
    if ($DB->tableExists('glpi_plugin_swcat_sqlreports')) {
        $DB->doQuery("DROP TABLE `glpi_plugin_swcat_sqlreports`");
    }
    if ($DB->tableExists('glpi_plugin_swcat_settings')) {
        $DB->doQuery("DROP TABLE `glpi_plugin_swcat_settings`");
    }
    // glpi-inv's triggers and their log.
    foreach (['glpi_plugin_swcat_triggers', 'glpi_plugin_swcat_trigger_log'] as $t) {
        if ($DB->tableExists($t)) {
            $DB->doQuery("DROP TABLE `$t`");
        }
    }

    return true;
}

/**
 * Saved report definitions, as id => label.
 *
 * Kept in setup.php rather than inc/ because plugin_init_swcat() needs it and
 * setup.php is the only file guaranteed loaded at that point.
 *
 * @return array<int,string>
 */
function plugin_swcat_saved_reports(): array
{
    /** @var DBmysql $DB */
    global $DB;

    if (!isset($DB) || !$DB->connected || !$DB->tableExists('glpi_plugin_swcat_reports')) {
        return [];
    }

    $out = [];
    foreach ($DB->request([
        'SELECT' => ['id', 'name'],
        'FROM'   => 'glpi_plugin_swcat_reports',
        'WHERE'  => ['is_active' => 1],
        'ORDER'  => 'name',
    ]) as $row) {
        $out[(int) $row['id']] = $row['name'];
    }

    return $out;
}

/**
 * Saved SQL reports, as id => label.
 *
 * Also creates the table on an install that predates SQL reports: init runs
 * only for an active plugin, so this is the first request after the plugin
 * update. Same single small indexed read as plugin_swcat_saved_reports().
 *
 * @return array<int,string>
 */
function plugin_swcat_saved_sql_reports(): array
{
    /** @var DBmysql $DB */
    global $DB;

    if (!isset($DB) || !$DB->connected) {
        return [];
    }

    require_once __DIR__ . '/inc/sql_report.php';
    try {
        swcat_sql_ensure_table($DB);
    } catch (\Throwable $e) {
        // Never take GLPI's pages down for a menu entry.
        return [];
    }

    $out = [];
    foreach ($DB->request([
        'SELECT' => ['id', 'name'],
        'FROM'   => SWCAT_SQL_TABLE,
        'WHERE'  => ['is_active' => 1],
        'ORDER'  => 'name',
        'LIMIT'  => SWCAT_SQL_MAX_REPORTS,
    ]) as $row) {
        $out[(int) $row['id']] = $row['name'];
    }

    return $out;
}
