<?php

/**
 * Restore a computer's status when its agent comes back.
 *
 * WHY. GLPI's stale-agents setting (Administration > Inventory, applied daily
 * by Agent::cronCleanoldagents, Agent.php:814) can set a computer whose agent
 * went silent to a status such as "Not reporting" (Agent.php:872), and
 * glpi-inv's rule runner can do the same. Neither ever sets it back: once the
 * agent reports again, the computer keeps the stale status until a person
 * changes it. This does the reverse, on the inventory that proves the agent
 * is back.
 *
 * WHAT IT RESTORES, without guessing. GLPI's own history: every status change
 * is a glpi_logs row with old_id/new_id (Log::constructHistory, Log.php:189,
 * Log::history, Log.php:245). The newest row that set the CURRENT status
 * names the status before it. No row, no restore - this never invents a
 * status.
 *
 * WHEN. Only on an update that stamps last_inventory_update, which
 * MainAsset::prepare does on every stored submission (MainAsset.php:145) and
 * nothing else does; only while the computer is in one of the stale
 * statuses. A person editing the computer, or any other update, is ignored.
 *
 * HOW. Through Computer::update(), never SQL, so GLPI's history and
 * notifications apply. With is_dynamic => 1, as GLPI's own task does
 * (Agent.php:890): without it CommonDBTM::manageLocks (CommonDBTM.php:1913)
 * would LOCK states_id on the computer. And because of that same mechanism, a
 * status a person locked by setting it by hand is left alone -
 * CommonDBTM::cleanLockeds drops a dynamic update of a locked field.
 *
 * OFF BY DEFAULT. Enabled only by a row in this plugin's own settings table:
 *   INSERT INTO glpi_plugin_swcat_settings (name, value)
 *   VALUES ('restore_status_on_inventory', '1')
 *   ON DUPLICATE KEY UPDATE value = VALUES(value);
 * Which statuses count as stale: 'restore_from_states', a comma-separated
 * list of glpi_states ids; when absent, GLPI's own stale_agents_status.
 *
 * NEVER BREAKS AN INVENTORY. Every failure is caught and logged to
 * files/_log/swcat.log; the submission carries on as if this did not exist.
 */

const SWCAT_SETTINGS_TABLE = 'glpi_plugin_swcat_settings';

/**
 * Creates the settings table if it is missing. Called from install, from
 * plugin_init (every request, so it exists as soon as this code is loaded),
 * and from swcat_setting() as a last resort.
 */
function swcat_settings_ensure_table(DBmysql $DB): void
{
    if ($DB->tableExists(SWCAT_SETTINGS_TABLE)) {
        return;
    }
    // Named glpi_plugin_swcat_* so the schema checker ignores it (see
    // plugin_swcat_install). Engine/charset copied from GLPI's own tables.
    $DB->doQuery(
        "CREATE TABLE `glpi_plugin_swcat_settings` (
            `name`     varchar(100) NOT NULL,
            `value`    text         DEFAULT NULL,
            `date_mod` timestamp    NULL DEFAULT NULL,
            PRIMARY KEY (`name`)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC"
    );
}

/**
 * One setting, read once per request. Null when unset.
 */
function swcat_setting(DBmysql $DB, string $name): ?string
{
    static $cache = null;
    if ($cache === null) {
        $cache = [];
        swcat_settings_ensure_table($DB);
        foreach ($DB->request(['FROM' => SWCAT_SETTINGS_TABLE]) as $row) {
            $cache[$row['name']] = $row['value'];
        }
    }
    return $cache[$name] ?? null;
}

/**
 * The status ids that mean "agent went quiet".
 *
 * @return int[]
 */
function swcat_restore_from_states(DBmysql $DB): array
{
    $own = trim((string) swcat_setting($DB, 'restore_from_states'));
    if ($own !== '') {
        return array_values(array_filter(
            array_map('intval', explode(',', $own)),
            static fn(int $id) => $id > 0
        ));
    }
    $conf = Config::getConfigurationValues('inventory', ['stale_agents_status']);
    $id = (int) ($conf['stale_agents_status'] ?? 0);
    return $id > 0 ? [$id] : [];
}

/**
 * The search option GLPI logs a computer's status change under - 31 in
 * 12.0.1 (Computer.php:463), found by its table rather than hardcoded so a
 * renumbering does not make this read the wrong history.
 */
function swcat_status_search_option(): ?int
{
    foreach (SearchOption::getOptionsForItemtype(Computer::class) as $id => $opt) {
        // Table AND linkfield, the pair Log::constructHistory matches on
        // (Log.php:175), so this finds the option the history was written under.
        if (
            is_array($opt)
            && ($opt['table'] ?? null) === State::getTable()
            && ($opt['linkfield'] ?? 'states_id') === 'states_id'
        ) {
            return (int) $id;
        }
    }
    return null;
}

/**
 * The ITEM_UPDATE callback's body. See the file comment.
 */
function swcat_restore_status_on_inventory(Computer $computer): void
{
    // Our own update below fires ITEM_UPDATE again; it has no
    // last_inventory_update in it so it would stop at the next check anyway,
    // but a guard is cheaper than relying on that.
    static $running = false;
    if ($running) {
        return;
    }

    /** @var DBmysql $DB */
    global $DB;

    try {
        if (swcat_setting($DB, 'restore_status_on_inventory') !== '1') {
            return;
        }
        if (!in_array('last_inventory_update', $computer->updates ?? [], true)) {
            return;
        }
        $held = (int) ($computer->fields['states_id'] ?? 0);
        if ($held <= 0 || !in_array($held, swcat_restore_from_states($DB), true)) {
            return;
        }
        $option = swcat_status_search_option();
        if ($option === null) {
            return;
        }

        $row = $DB->request([
            'SELECT' => ['old_id'],
            'FROM'   => 'glpi_logs',
            'WHERE'  => [
                'itemtype'         => Computer::class,
                'items_id'         => $computer->getID(),
                'id_search_option' => $option,
                'new_id'           => $held,
            ],
            'ORDER'  => ['id DESC'],
            'LIMIT'  => 1,
        ])->current();
        if ($row === null) {
            return; // never guess a status
        }
        $restore = (int) $row['old_id'];
        if ($restore === $held) {
            return;
        }

        $running = true;
        $update = new Computer();
        $update->update([
            'id'         => $computer->getID(),
            'states_id'  => $restore,
            'is_dynamic' => 1,
        ]);
        Toolbox::logInFile(
            'swcat',
            sprintf(
                "restore: computer %d status %d -> %d (agent reported again)\n",
                $computer->getID(),
                $held,
                $restore
            )
        );
    } catch (\Throwable $e) {
        Toolbox::logInFile(
            'swcat',
            sprintf("restore: computer %d skipped: %s\n", $computer->getID(), $e->getMessage())
        );
    } finally {
        $running = false;
    }
}
