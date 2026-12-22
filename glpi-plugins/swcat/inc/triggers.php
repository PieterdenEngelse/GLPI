<?php

/**
 * Triggers - glpi-inv's Trigger maker, inside GLPI.
 *
 * A trigger is a ROW in glpi_plugin_swcat_triggers, never generated PHP:
 * "when <field> of a <itemtype> <changes / becomes x / ...>, do <action>".
 * glpi-inv writes the rows (behind GLPI_INV_TRIGGER_WRITES); this file reads
 * them. setup.php registers GLPI's item hooks for every itemtype that has an
 * active trigger, read once per request, so a new row works on the next GLPI
 * request with no code change, no rebuild and nothing OS-specific.
 *
 * What a hook sees (CommonDBTM, GLPI 12.0.1):
 *   ITEM_UPDATE  $item->updates = changed field names, $item->oldvalues = their
 *                old values (CommonDBTM.php:1760-1792), $item->fields = new.
 *   ITEM_ADD     $item->fields: the new record.
 *   ITEM_PURGE   $item->fields: the record as it was.
 *
 * Every run is written to glpi_plugin_swcat_trigger_log. An action that fails
 * is logged and swallowed: a trigger must never break a GLPI save.
 *
 * Writes to GLPI data happen only through GLPI's own classes (update(),
 * ITILFollowup::add()), never SQL - glpi-inv's rule. An update of an
 * inventoried (is_dynamic) asset passes is_dynamic, or GLPI would lock the
 * field against the next inventory (docs/claude/writes.md, "Field locks").
 */

const SWCAT_TRIGGERS_TABLE = 'glpi_plugin_swcat_triggers';
const SWCAT_TRIGGER_LOG_TABLE = 'glpi_plugin_swcat_trigger_log';

/** The tables, made on the first request after this code lands. */
function swcat_triggers_ensure_tables(DBmysql $DB): void
{
    if (!$DB->tableExists(SWCAT_TRIGGERS_TABLE)) {
        $DB->doQuery(
            "CREATE TABLE `glpi_plugin_swcat_triggers` (
                `id`              int unsigned NOT NULL AUTO_INCREMENT,
                `name`            varchar(255) NOT NULL DEFAULT '',
                `itemtype`        varchar(100) NOT NULL,
                `field`           varchar(100) NOT NULL DEFAULT '',
                `on_event`        varchar(20)  NOT NULL DEFAULT 'update',
                `condition_op`    varchar(20)  NOT NULL DEFAULT 'changes',
                `condition_value` text         DEFAULT NULL,
                `action_type`     varchar(40)  NOT NULL DEFAULT 'log',
                `action_args`     text         DEFAULT NULL,
                `is_active`       tinyint      NOT NULL DEFAULT 0,
                `date_creation`   timestamp    NULL DEFAULT NULL,
                `date_mod`        timestamp    NULL DEFAULT NULL,
                PRIMARY KEY (`id`),
                KEY `itemtype` (`itemtype`, `is_active`)
            ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC"
        );
    }
    if (!$DB->tableExists(SWCAT_TRIGGER_LOG_TABLE)) {
        $DB->doQuery(
            "CREATE TABLE `glpi_plugin_swcat_trigger_log` (
                `id`          int unsigned NOT NULL AUTO_INCREMENT,
                `triggers_id` int unsigned NOT NULL,
                `itemtype`    varchar(100) NOT NULL,
                `items_id`    int unsigned NOT NULL DEFAULT 0,
                `field`       varchar(100) NOT NULL DEFAULT '',
                `old_value`   text         DEFAULT NULL,
                `new_value`   text         DEFAULT NULL,
                `action_type` varchar(40)  NOT NULL DEFAULT '',
                `ok`          tinyint      NOT NULL DEFAULT 0,
                `message`     text         DEFAULT NULL,
                `date`        timestamp    NULL DEFAULT NULL,
                PRIMARY KEY (`id`),
                KEY `triggers_id` (`triggers_id`),
                KEY `date` (`date`)
            ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC"
        );
    }
}

/**
 * The active triggers, by itemtype - read once per request.
 *
 * @return array<string, list<array>>
 */
function swcat_triggers_active(DBmysql $DB, bool $reload = false): array
{
    static $cache = null;
    if ($cache !== null && !$reload) {
        return $cache;
    }
    $cache = [];
    try {
        swcat_triggers_ensure_tables($DB);
        foreach ($DB->request(['FROM' => SWCAT_TRIGGERS_TABLE, 'WHERE' => ['is_active' => 1]]) as $row) {
            $cache[$row['itemtype']][] = $row;
        }
    } catch (\Throwable $e) {
        $cache = [];
    }
    return $cache;
}

/** Does the new value meet the trigger's condition? */
function swcat_trigger_matches(array $t, $old, $new): bool
{
    $v = (string)($t['condition_value'] ?? '');
    $n = $new === null ? '' : (string)$new;
    switch ($t['condition_op']) {
        case 'changes':
            return (string)$old !== $n;
        case 'equals':
            return $n === $v;
        case 'not_equals':
            return $n !== $v;
        case 'in':
            return in_array($n, array_map('trim', explode(',', $v)), true);
        case 'contains':
            return $v !== '' && stripos($n, $v) !== false;
        case 'is_empty':
            return $n === '' || $n === '0';
        case 'is_not_empty':
            return $n !== '' && $n !== '0';
        default:
            return false;
    }
}

/** {field} placeholders in a text, from the item and the change. */
function swcat_trigger_text(string $text, CommonDBTM $item, string $field, $old, $new): string
{
    $vars = [
        '{itemtype}' => $item::class,
        '{id}'       => (string)($item->fields['id'] ?? ''),
        '{name}'     => (string)($item->fields['name'] ?? ''),
        '{field}'    => $field,
        '{old}'      => (string)$old,
        '{new}'      => (string)$new,
    ];
    return strtr($text, $vars);
}

/**
 * Runs one trigger's action. Returns [ok, message].
 *
 * @return array{0:bool,1:string}
 */
function swcat_trigger_act(array $t, CommonDBTM $item, string $field, $old, $new): array
{
    $args = json_decode((string)($t['action_args'] ?? ''), true) ?: [];
    switch ($t['action_type']) {
        case 'log':
            return [true, swcat_trigger_text((string)($args['message'] ?? '{itemtype} {id}: {field} {old} -> {new}'), $item, $field, $old, $new)];

        case 'set_field':
            $target = (string)($args['field'] ?? '');
            if ($target === '' || !array_key_exists($target, $item->fields)) {
                return [false, "set_field: " . $item::class . " has no field \"$target\""];
            }
            $input = ['id' => $item->fields['id'], $target => swcat_trigger_text((string)($args['value'] ?? ''), $item, $field, $old, $new)];
            if (!empty($item->fields['is_dynamic'])) {
                $input['is_dynamic'] = 1;   // no field lock (writes.md)
            }
            $fresh = new ($item::class)();
            $ok = $fresh->getFromDB($item->fields['id']) && $fresh->update($input);
            return [$ok, $ok ? "set $target" : "set_field: GLPI refused the update of $target"];

        case 'followup':
            if (!in_array($item::class, ['Ticket', 'Change', 'Problem'], true)) {
                return [false, 'followup: only tickets, changes and problems have follow-ups'];
            }
            $fu = new ITILFollowup();
            $id = $fu->add([
                'itemtype'   => $item::class,
                'items_id'   => $item->fields['id'],
                'content'    => swcat_trigger_text((string)($args['content'] ?? '{field} changed from {old} to {new}'), $item, $field, $old, $new),
                'is_private' => !empty($args['private']) ? 1 : 0,
            ]);
            return [(bool)$id, $id ? "follow-up $id added" : 'followup: GLPI refused the follow-up'];

        case 'webhook':
            $url = (string)($args['url'] ?? '');
            if (!preg_match('#^https?://#i', $url)) {
                return [false, 'webhook: no http(s) URL'];
            }
            $body = json_encode([
                'trigger'  => (int)$t['id'],
                'itemtype' => $item::class,
                'id'       => (int)($item->fields['id'] ?? 0),
                'field'    => $field,
                'old'      => $old,
                'new'      => $new,
            ]);
            $ctx = stream_context_create(['http' => [
                'method'        => 'POST',
                'header'        => "Content-Type: application/json\r\n",
                'content'       => $body,
                'timeout'       => 5,
                'ignore_errors' => true,
            ]]);
            $res = @file_get_contents($url, false, $ctx);
            $status = isset($http_response_header[0]) ? $http_response_header[0] : 'no answer';
            return [$res !== false && preg_match('# 2\d\d #', $status) === 1, "webhook: $status"];

        default:
            return [false, "unknown action {$t['action_type']}"];
    }
}

/** Every matching trigger of $item for $event ('add', 'update', 'purge'). */
function swcat_triggers_fire(CommonDBTM $item, string $event): void
{
    /** @var DBmysql $DB */
    global $DB;
    static $depth = 0;
    if ($depth > 0) {
        return;   // an action's own update must not set off triggers again
    }
    $triggers = swcat_triggers_active($DB)[$item::class] ?? [];
    if (!$triggers) {
        return;
    }
    $depth++;
    try {
        foreach ($triggers as $t) {
            if ($t['on_event'] !== $event) {
                continue;
            }
            $field = (string)$t['field'];
            if ($event === 'update') {
                if (!in_array($field, $item->updates ?? [], true)) {
                    continue;
                }
                $old = $item->oldvalues[$field] ?? null;
                $new = $item->fields[$field] ?? null;
            } else {
                $old = null;
                $new = $field !== '' ? ($item->fields[$field] ?? null) : null;
            }
            if ($field !== '' && !swcat_trigger_matches($t, $old, $new)) {
                continue;
            }
            try {
                [$ok, $msg] = swcat_trigger_act($t, $item, $field, $old, $new);
            } catch (\Throwable $e) {
                [$ok, $msg] = [false, get_class($e) . ': ' . $e->getMessage()];
            }
            try {
                $DB->insert(SWCAT_TRIGGER_LOG_TABLE, [
                    'triggers_id' => $t['id'],
                    'itemtype'    => $item::class,
                    'items_id'    => (int)($item->fields['id'] ?? 0),
                    'field'       => $field,
                    'old_value'   => $old === null ? null : (string)$old,
                    'new_value'   => $new === null ? null : (string)$new,
                    'action_type' => $t['action_type'],
                    'ok'          => $ok ? 1 : 0,
                    'message'     => mb_substr($msg, 0, 1000),
                    'date'        => date('Y-m-d H:i:s'),
                ]);
            } catch (\Throwable $e) {
                // A log that cannot be written must not break the save either.
            }
        }
    } finally {
        $depth--;
    }
}
