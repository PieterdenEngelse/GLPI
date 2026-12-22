<?php

/**
 * Tests one trigger inside GLPI, with GLPI's own classes - for glpi-inv's
 * Trigger maker (POST /api/triggers/{id}/test, GLPI_INV_TRIGGER_TESTS).
 *
 *   GET /plugins/swcat/front/trigger_test.php?id=<trigger>&token=<one-time token>
 *
 * No GLPI login: setup.php marks this one script STRATEGY_NO_CHECK. Instead it
 * needs the token glpi-inv has just written into glpi_plugin_swcat_settings
 * (trigger_test_token, valid until trigger_test_token_until); the token is
 * deleted by the first request that uses it, right or wrong.
 *
 * 1. A test copy of the trigger, active, whose action only writes a log line -
 *    the real trigger's action (a webhook, a follow-up) never runs in a test.
 * 2. A test item of the trigger's itemtype: add()ed with GLPI's own class.
 * 3. The event: for "update" the field is set to a value that meets the
 *    condition, through update(); for "add" the add itself; for "purge" a purge.
 * 4. The test copy logged a run for the test item: the hook fired.
 * 5. Clean-up: the test item is purged, the test copy and its log deleted.
 *
 * Answers JSON: {ok, steps: [{name, ok, detail}]}.
 */

require_once Plugin::getPhpDir('swcat') . '/inc/status_restore.php';
require_once Plugin::getPhpDir('swcat') . '/inc/triggers.php';

global $DB, $PLUGIN_HOOKS;
header('Content-Type: application/json');

$steps = [];
$step = function (string $name, bool $ok, string $detail) use (&$steps): bool {
    $steps[] = ['name' => $name, 'ok' => $ok, 'detail' => $detail];
    return $ok;
};
$finish = function () use (&$steps): void {
    $ok = !array_filter($steps, fn($s) => !$s['ok']);
    echo json_encode(['ok' => $ok, 'steps' => $steps]);
    exit;
};

// ---- The token: one use, and only before it expires ----
$given = (string)($_GET['token'] ?? '');
$token = swcat_setting($DB, 'trigger_test_token');
$until = (int)swcat_setting($DB, 'trigger_test_token_until');
$DB->delete(SWCAT_SETTINGS_TABLE, ['name' => ['trigger_test_token', 'trigger_test_token_until']]);
if ($token === null || $given === '' || !hash_equals($token, $given) || $until < time()) {
    http_response_code(403);
    $step('Token', false, 'no valid test token: glpi-inv writes one just before it calls this page');
    $finish();
}

$id = (int)($_GET['id'] ?? 0);
$trigger = null;
foreach ($DB->request(['FROM' => SWCAT_TRIGGERS_TABLE, 'WHERE' => ['id' => $id], 'LIMIT' => 1]) as $row) {
    $trigger = $row;
}
if (!$trigger) {
    $step('Trigger', false, "no trigger $id");
    $finish();
}
$itemtype = (string)$trigger['itemtype'];
$field = (string)$trigger['field'];
$event = (string)$trigger['on_event'];
if (!class_exists($itemtype) || !is_subclass_of($itemtype, 'CommonDBTM')) {
    $step('Itemtype', false, "$itemtype is not a GLPI item class");
    $finish();
}

/** A value for the field that meets the trigger's condition. */
$valueFor = function (array $t, $current) use ($DB, $field) {
    $v = (string)($t['condition_value'] ?? '');
    switch ($t['condition_op']) {
        case 'equals':
            return $v;
        case 'in':
            return trim(explode(',', $v)[0]);
        case 'contains':
            return 'glpi-inv test ' . $v;
        case 'is_empty':
            return str_ends_with($field, '_id') ? 0 : '';
        default:   // changes, not_equals, is_not_empty
            if (str_ends_with($field, '_id')) {
                $fk = getItemtypeForForeignKeyField($field);
                if ($fk && class_exists($fk) && is_subclass_of($fk, 'CommonDBTM')) {
                    foreach ($DB->request(['SELECT' => 'id', 'FROM' => $fk::getTable(), 'WHERE' => ['NOT' => ['id' => (int)$current]], 'LIMIT' => 1]) as $r) {
                        return (int)$r['id'];
                    }
                }
                return (int)$current + 1;
            }
            $s = 'glpi-inv test ' . date('His');
            return $t['condition_op'] === 'not_equals' && $s === $v ? $s . ' 2' : $s;
    }
};

$testId = 0;
$itemId = 0;
$item = new $itemtype();
try {
    // 1. Test copy of the trigger: active, log only.
    $testId = (int)$DB->insert(SWCAT_TRIGGERS_TABLE, [
        'name'            => 'glpi-inv test of trigger ' . $id,
        'itemtype'        => $itemtype,
        'field'           => $field,
        'on_event'        => $event,
        'condition_op'    => $trigger['condition_op'],
        'condition_value' => $trigger['condition_value'],
        'action_type'     => 'log',
        'action_args'     => json_encode(['message' => 'glpi-inv test: {field} {old} -> {new}']),
        'is_active'       => 1,
        'date_creation'   => date('Y-m-d H:i:s'),
    ]) ? (int)$DB->insertId() : 0;
    $step('Test copy of the trigger', $testId > 0, $testId ? "trigger $testId, log-only" : 'could not insert it');
    if (!$testId) $finish();
    // Its hooks, as setup.php would register them on the next request.
    swcat_triggers_active($DB, true);
    $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_UPDATE]['swcat'][$itemtype] = 'plugin_swcat_item_updated';
    $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_ADD]['swcat'][$itemtype] = 'plugin_swcat_item_added';
    $PLUGIN_HOOKS[\Glpi\Plugin\Hooks::ITEM_PURGE]['swcat'][$itemtype] = 'plugin_swcat_item_purged';

    // 2. + 3. The test item and the event.
    $input = ['name' => 'glpi-inv trigger test ' . date('His'), 'entities_id' => 0];
    if ($event === 'add' && $field !== '') {
        $input[$field] = $valueFor($trigger, null);
    }
    $itemId = (int)$item->add($input);
    if (!$itemId) {
        $step('Test item', false, "GLPI refused to add a test $itemtype (it may need fields this test does not fill)");
        throw new RuntimeException('stop');
    }
    $step('Test item', true, "$itemtype $itemId added");
    if ($event === 'update') {
        $new = $valueFor($trigger, $item->fields[$field] ?? null);
        $upd = new $itemtype();
        $upd->getFromDB($itemId);
        $ok = $upd->update(['id' => $itemId, $field => $new]);
        $step('Change made', (bool)$ok, $ok ? "$field set to " . json_encode($new) : "GLPI refused to change $field");
    } elseif ($event === 'purge') {
        $ok = $item->delete(['id' => $itemId], true);
        $step('Change made', (bool)$ok, $ok ? "$itemtype $itemId purged" : 'GLPI refused the purge');
        if ($ok) $itemId = 0;
    }

    // 4. Did the hook fire?
    $fired = 0;
    foreach ($DB->request(['COUNT' => 'n', 'FROM' => SWCAT_TRIGGER_LOG_TABLE, 'WHERE' => ['triggers_id' => $testId]]) as $r) {
        $fired = (int)$r['n'];
    }
    $step('The trigger fired', $fired > 0, $fired ? "logged $fired run(s) for the test item" : 'nothing logged: the hook did not fire, or the condition was not met');
} catch (\Throwable $e) {
    if ($e->getMessage() !== 'stop') {
        $step('Error', false, get_class($e) . ': ' . $e->getMessage());
    }
} finally {
    // 5. Clean up.
    $left = [];
    try {
        if ($itemId) {
            $del = new $itemtype();
            if (!$del->delete(['id' => $itemId], true)) $left[] = "$itemtype $itemId";
        }
    } catch (\Throwable $e) { $left[] = "$itemtype $itemId ({$e->getMessage()})"; }
    try {
        if ($testId) {
            $DB->delete(SWCAT_TRIGGER_LOG_TABLE, ['triggers_id' => $testId]);
            $DB->delete(SWCAT_TRIGGERS_TABLE, ['id' => $testId]);
        }
    } catch (\Throwable $e) { $left[] = "test trigger $testId ({$e->getMessage()})"; }
    if ($testId) {
        $step('Clean-up', !$left, $left ? 'left behind: ' . implode('; ', $left) : 'test item purged, test copy of the trigger and its log deleted');
    }
}
$finish();
