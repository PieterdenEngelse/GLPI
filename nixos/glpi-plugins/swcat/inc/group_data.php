<?php

/**
 * Generic "count CIs by a dropdown field" engine.
 *
 * Supersedes the location-only logic in divider_data.php, which stays for the
 * file-based CMDB report. A definition names a `group_by` column and this
 * works out the rest: which CI types carry that column, what the linked
 * dropdown is called, whether it is a tree and therefore rollable-up, and what
 * search URL drills into each cell.
 *
 * Separated from report/ so it can be exercised from CLI - see gl_report.md
 * §6. The first version of the relationship query shipped with a self-join
 * MariaDB rejected outright, and it reached a browser as a bare "An unexpected
 * error occurred" because nothing had ever run it.
 */

use Glpi\DBAL\QueryExpression;

/** Label for CIs with no value in the grouped field. */
const SWCAT_NONE = '(none)';

/**
 * Every CI type that can carry a location, with whether its table also has
 * `is_template`.
 *
 * Four of these lack the column. Filtering a column that does not exist is a
 * fatal error rather than a harmless extra, so the flag is per table and was
 * read out of information_schema, not assumed.
 */
const SWCAT_CI_TYPES = [
    'Computer'           => ['glpi_computers', true],
    'NetworkEquipment'   => ['glpi_networkequipments', true],
    'Printer'            => ['glpi_printers', true],
    'Monitor'            => ['glpi_monitors', true],
    'Phone'              => ['glpi_phones', true],
    'Peripheral'         => ['glpi_peripherals', true],
    'Rack'               => ['glpi_racks', true],
    'Enclosure'          => ['glpi_enclosures', true],
    'PDU'                => ['glpi_pdus', true],
    'PassiveDCEquipment' => ['glpi_passivedcequipments', true],
    'Certificate'        => ['glpi_certificates', true],
    'Contract'           => ['glpi_contracts', true],
    'SoftwareLicense'    => ['glpi_softwarelicenses', true],
    'Software'           => ['glpi_softwares', true],
    'Appliance'          => ['glpi_appliances', false],
    'DatabaseInstance'   => ['glpi_databaseinstances', false],
    'Line'               => ['glpi_lines', false],
    'Unmanaged'          => ['glpi_unmanageds', false],
];

/**
 * What a `group_by` column resolves to.
 *
 * @return array{table:string,itemtype:?string,is_tree:bool,label:string}|null
 *         null when the column names no known dropdown
 */
function swcat_group_field(string $group_by): ?array
{
    /** @var DBmysql $DB */
    global $DB;

    // getTableNameForForeignKeyField() is pure string manipulation: it happily
    // turns `nonsense_id` into `glpi_nonsenses`. Without the tableExists check
    // a typo produces an empty report with all eighteen CI types listed as
    // "skipped", which looks like a data problem rather than a bad definition.
    $table = getTableNameForForeignKeyField($group_by);
    if ($table === '' || !$DB->tableExists($table)) {
        return null;
    }

    $itemtype = getItemTypeForTable($table);
    $item     = $itemtype !== null ? getItemForItemtype($itemtype) : false;

    return [
        'table'    => $table,
        'itemtype' => $itemtype,
        // Only a tree can be rolled up to a root. Asking for rollup on
        // Manufacturer is meaningless rather than wrong, so it is ignored
        // rather than refused - and the page says which it did.
        'is_tree'  => $item instanceof CommonTreeDropdown,
        'label'    => $item !== false ? $itemtype::getTypeName(1) : $group_by,
    ];
}

/**
 * Count one CI table, grouped by `group_by`.
 *
 * With `$rollup` on a tree field the key is the first segment of
 * `completename` - GLPI rewrites that column on every tree write and
 * regenerates descendants on rename, so it is authoritative, and unlike
 * matching an id it aggregates from any depth. Without rollup, or on a
 * non-tree field, the key is the dropdown's own name.
 *
 * @return array<string,int>
 */
function swcat_count_by(
    string $table,
    bool $has_template,
    string $group_by,
    array $field,
    bool $rollup,
    array $filters = []
): array {
    /** @var DBmysql $DB */
    global $DB;

    $where = ['is_deleted' => 0];
    if ($has_template) {
        $where['is_template'] = 0;
    }
    // Entity scope is enforced in application code, never by the database.
    $where += getEntitiesRestrictCriteria($table);

    foreach ($filters as $column => $value) {
        // Silently skipping an unknown filter column would quietly widen the
        // result; skipping it loudly is not possible here, so the renderer
        // reports which filters it applied.
        if ($value !== null && $value !== '' && $DB->fieldExists($table, $column)) {
            $where["$table.$column"] = $value;
        }
    }

    $joined = $field['table'];
    $key    = $rollup && $field['is_tree']
        ? sprintf("SUBSTRING_INDEX(%s, ' > ', 1)", $DB->quoteName("$joined.completename"))
        : $DB->quoteName("$joined.name");

    $rows = [];
    $iterator = $DB->request([
        'SELECT'    => [
            new QueryExpression($key, 'grp'),
            new QueryExpression('COUNT(*) AS ' . $DB->quoteName('cpt')),
        ],
        'FROM'      => $table,
        'LEFT JOIN' => [
            $joined => ['ON' => [$joined => 'id', $table => $group_by]],
        ],
        'WHERE'     => $where,
        'GROUPBY'   => 'grp',
    ]);

    foreach ($iterator as $row) {
        $rows[$row['grp'] ?? SWCAT_NONE] = (int) $row['cpt'];
    }

    return $rows;
}

/**
 * Drill-down URL for one cell.
 *
 * Two things that go wrong quietly, both measured rather than assumed:
 *
 * 1. The search option id for a given dropdown is NOT the same on every
 *    itemtype - location is 3 on seventeen CI types and 8 on Contract. It has
 *    to be autodetected by matching the table, the way nbItemByFk() does.
 * 2. With rollup the searchtype must be `under`, not `equals`: the value is a
 *    tree root and the items sit on descendants, so `equals` returns zero.
 *    1363 software under `Local` gave 0 with `equals` and 1363 with `under`.
 *    Dashboard cards hardcode `equals`, which is exactly why they cannot roll
 *    a subtree up.
 */
function swcat_cell_url(string $class, array $field, ?int $value_id, bool $rollup): ?string
{
    if (!class_exists($class)) {
        return null;
    }

    $so = null;
    foreach ((new $class())->rawSearchOptions() as $opt) {
        if (($opt['table'] ?? '') === $field['table']) {
            $so = $opt['id'];
            break;
        }
    }
    if ($so === null) {
        return null;
    }

    $url = $class::getSearchURL(false);

    return $url . (str_contains($url, '?') ? '&' : '?') . Toolbox::append_params([
        'criteria' => [[
            'field'      => $so,
            // "no value" is a genuine exact match on 0, never a subtree.
            'searchtype' => ($value_id !== null && $rollup && $field['is_tree']) ? 'under' : 'equals',
            'value'      => $value_id ?? 0,
        ]],
        'reset' => 'reset',
    ]);
}

/** The itemtype's own list, unfiltered — what a row label points at. */
function swcat_itemtype_list_url(string $class): ?string
{
    if (!class_exists($class)) {
        return null;
    }
    $url = $class::getSearchURL(false);

    return $url . (str_contains($url, '?') ? '&' : '?') . Toolbox::append_params(['reset' => 'reset']);
}

/**
 * Totals, computed here rather than in the template.
 *
 * Twig discards variables assigned inside a `for` loop once the loop ends, so
 * accumulating a column or grand total in markup silently renders zero.
 */
function swcat_totals(array $rows, array $columns): array
{
    $row_totals = [];
    $col_totals = array_fill_keys($columns, 0);
    $grand      = 0;

    foreach ($rows as $itemtype => $counts) {
        $row_totals[$itemtype] = array_sum($counts);
        $grand                += $row_totals[$itemtype];
        foreach ($columns as $c) {
            $col_totals[$c] += $counts[$c] ?? 0;
        }
    }

    return compact('rows', 'row_totals', 'col_totals', 'grand');
}

/**
 * Owner types whose membership runs through a polymorphic link table.
 *
 * These carry no grouped field of their own worth counting - a contract is not
 * "in" a location - so each is counted under the group value of the CIs it is
 * linked to. `glpi_items_softwarelicenses` is the case that justifies the
 * whole section: GLPI's own search cannot make that join, because
 * SoftwareLicense has no Computer in its metacriteria list even though the
 * link table is right there.
 *
 * owner class => [owner table, has is_template, link table, owner fk in it]
 */
const SWCAT_RELATIONS = [
    'Contract'        => ['glpi_contracts', true, 'glpi_contracts_items', 'contracts_id'],
    'Certificate'     => ['glpi_certificates', true, 'glpi_certificates_items', 'certificates_id'],
    'SoftwareLicense' => ['glpi_softwarelicenses', true, 'glpi_items_softwarelicenses', 'softwarelicenses_id'],
];

/**
 * Count one owner type by the group value of the CIs it links to.
 *
 * Deduped on the owner id across every CI type, so a contract covering forty
 * servers counts once per column rather than forty times, and one covering a
 * Computer and a Software in the same column still counts once. An owner
 * spanning two columns appears under each, which is deliberate - it genuinely
 * touches both.
 *
 * The owning table is excluded from the candidate list on purpose. Contract,
 * Certificate and SoftwareLicense each appear in SWCAT_CI_TYPES *and* own one
 * of these queries, so joining the candidate without excluding the owner emits
 * `FROM glpi_contracts INNER JOIN ... INNER JOIN glpi_contracts` with no alias
 * and MariaDB rejects it outright: "Not unique table/alias: 'glpi_contracts'
 * (1066)". That reached a browser once as a bare "An unexpected error
 * occurred". Aliasing would make it run, but a contract linked to a contract
 * is not something GLPI models, so skipping is the fix *and* the semantics.
 *
 * @return array<string,int>
 */
function swcat_count_by_relation(
    string $table,
    bool $has_template,
    string $link_table,
    string $link_field,
    string $group_by,
    array $field,
    bool $rollup
): array {
    /** @var DBmysql $DB */
    global $DB;

    if (!$DB->tableExists($link_table)) {
        return [];
    }

    $where = ["$table.is_deleted" => 0];
    if ($has_template) {
        $where["$table.is_template"] = 0;
    }
    $where += getEntitiesRestrictCriteria($table);

    $joined = $field['table'];
    $key    = $rollup && $field['is_tree']
        ? sprintf("SUBSTRING_INDEX(%s, ' > ', 1)", $DB->quoteName("$joined.completename"))
        : $DB->quoteName("$joined.name");

    // column => set of owner ids, so an owner linked through two CI types in
    // the same column still counts once.
    $seen = [];
    foreach (SWCAT_CI_TYPES as $class => [$ci_table, $_tpl]) {
        if ($ci_table === $table || !class_exists($class)) {
            continue;
        }
        if (!$DB->fieldExists($ci_table, $group_by)) {
            continue;
        }

        // Owner ids, not counts. Counting per CI type and summing would count
        // one contract twice when it links to a Computer AND a Software in
        // the same column - measured on a seeded clone: two contracts
        // produced a total of three. Collecting ids and deduping across every
        // CI type gives the honest figure, "owners touching this value".
        $iterator = $DB->request([
            'SELECT'     => [
                new QueryExpression($key, 'grp'),
                new QueryExpression($DB->quoteName("$table.id") . ' AS ' . $DB->quoteName('owner')),
            ],
            'DISTINCT'   => true,
            'FROM'       => $table,
            'INNER JOIN' => [
                $link_table => [
                    'ON' => [$link_table => $link_field, $table => 'id'],
                ],
                $ci_table   => [
                    'ON' => [
                        $ci_table   => 'id',
                        $link_table => 'items_id',
                        ['AND' => [$link_table . '.itemtype' => $class]],
                    ],
                ],
            ],
            'LEFT JOIN'  => [
                $joined => ['ON' => [$joined => 'id', $ci_table => $group_by]],
            ],
            'WHERE'      => $where,
        ]);

        foreach ($iterator as $row) {
            $k = $row['grp'] ?? SWCAT_NONE;
            $seen[$k][(int) $row['owner']] = true;
        }
    }

    $rows = [];
    foreach ($seen as $k => $ids) {
        $rows[$k] = count($ids);
    }

    return $rows;
}

/**
 * Run one definition.
 *
 * @param array $def row from glpi_plugin_swcat_reports
 */
function swcat_run_definition(array $def): array
{
    /** @var DBmysql $DB */
    global $DB;

    $group_by = $def['group_by'] ?: 'locations_id';
    $field    = swcat_group_field($group_by);
    if ($field === null) {
        return ['error' => sprintf(__('Unknown group-by field "%s".', 'swcat'), $group_by)];
    }

    $only = null;
    if (!empty($def['itemtypes'])) {
        $decoded = json_decode($def['itemtypes'], true);
        if (is_array($decoded) && $decoded !== []) {
            $only = $decoded;
        }
    }

    $filters = [];
    if (!empty($def['filters'])) {
        $decoded = json_decode($def['filters'], true);
        if (is_array($decoded)) {
            $filters = $decoded;
        }
    }

    // Which owner types to count through their link tables. A definition that
    // names none gets no second table at all, which keeps the common case -
    // "count CIs by a field" - a single query set.
    $want_relations = [];
    if (!empty($def['relations'])) {
        $decoded = json_decode($def['relations'], true);
        if (is_array($decoded)) {
            $want_relations = $decoded;
        }
    }

    // Rollup is only meaningful on a tree. Asked for on a flat dropdown it is
    // dropped, and reported as dropped rather than silently honoured.
    $wanted_rollup = (bool) $def['rollup'];
    $rollup        = $wanted_rollup && $field['is_tree'];

    $rows    = [];
    $skipped = [];
    foreach (SWCAT_CI_TYPES as $class => [$table, $has_template]) {
        if (!class_exists($class)) {
            continue;
        }
        if ($only !== null && !in_array($class, $only, true)) {
            continue;
        }
        // Not every CI type carries every dropdown: Software has no
        // states_id, for one. Skipping is correct; counting it as zero would
        // claim the type has none of that thing, which is a different and
        // false statement.
        if (!$DB->fieldExists($table, $group_by)) {
            $skipped[] = $class;
            continue;
        }
        $counts = swcat_count_by($table, $has_template, $group_by, $field, $rollup, $filters);

        // An empty type is kept when the definition NAMED it, and dropped when
        // the definition asked for everything.
        //
        // Naming a type is asking a question about it, and "none" is an
        // answer: a report limited to Monitor that silently omits Monitor
        // because there are no monitors reads as broken, and the header still
        // says "Limited to: Monitor" above a table that never mentions it.
        // Asking for every type is different - there it would be eighteen rows
        // of zeros, and the types that matter are the ones with something in
        // them.
        if ($only !== null || array_sum($counts) > 0) {
            $rows[$class] = $counts;
        }
    }

    $related = [];
    foreach (SWCAT_RELATIONS as $class => [$otable, $otpl, $link_table, $link_field]) {
        if (!in_array($class, $want_relations, true) || !class_exists($class)) {
            continue;
        }
        $counts = swcat_count_by_relation(
            $otable,
            $otpl,
            $link_table,
            $link_field,
            $group_by,
            $field,
            $rollup
        );
        if (array_sum($counts) > 0) {
            $related[$class] = $counts;
        }
    }

    // Column order: real values alphabetically, "(none)" last so the eye lands
    // on it — unclassified CIs are the failure mode of any such grouping.
    $columns = [];
    foreach ([$rows, $related] as $set) {
        foreach ($set as $counts) {
            foreach (array_keys($counts) as $c) {
                $columns[$c] = true;
            }
        }
    }
    $columns = array_keys($columns);
    sort($columns);
    if (($i = array_search(SWCAT_NONE, $columns, true)) !== false) {
        unset($columns[$i]);
        $columns[] = SWCAT_NONE;
        $columns   = array_values($columns);
    }

    // Column name -> dropdown id, for drill-down. With rollup the names are
    // root nodes, so only level-1 rows can match; without it, any row can.
    $value_ids = [];
    $crit      = $rollup ? ['level' => 1] : [];
    if ($DB->fieldExists($field['table'], 'name')) {
        foreach ($DB->request([
            'SELECT' => ['id', 'name'],
            'FROM'   => $field['table'],
            'WHERE'  => $crit,
        ]) as $row) {
            $value_ids[$row['name']] = (int) $row['id'];
        }
    }

    $links      = [];
    $item_links = [];
    foreach (array_keys($related) as $class) {
        // Labels link out, counts do not: a relationship count has no
        // single-hop equivalent in GLPI's search, which would need a
        // metacriterion naming one linked itemtype while this spans all.
        $item_links[$class] = swcat_itemtype_list_url($class);
    }
    foreach (array_keys($rows) as $class) {
        $item_links[$class] = swcat_itemtype_list_url($class);
        foreach ($columns as $c) {
            $url = swcat_cell_url(
                $class,
                $field,
                $c === SWCAT_NONE ? null : ($value_ids[$c] ?? null),
                $rollup
            );
            if ($url !== null) {
                $links[$class][$c] = $url;
            }
        }
    }

    return [
        'columns'    => $columns,
        'section'    => swcat_totals($rows, $columns),
        'related'    => swcat_totals($related, $columns),
        'links'      => $links,
        'item_links' => $item_links,
        'none_label' => SWCAT_NONE,
        'meta'       => [
            'name'           => $def['name'],
            'group_label'    => $field['label'],
            'group_by'       => $group_by,
            'is_tree'        => $field['is_tree'],
            'rollup'         => $rollup,
            'rollup_dropped' => $wanted_rollup && !$field['is_tree'],
            'itemtypes'      => $only,
            'filters'        => $filters,
            'skipped'        => $skipped,
            'relations'      => array_keys($related),
        ],
    ];
}
