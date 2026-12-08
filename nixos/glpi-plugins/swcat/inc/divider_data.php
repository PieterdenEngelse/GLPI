<?php

/**
 * Data layer for the CMDB divider report.
 *
 * Separated from report/cmdb_divider.php so the queries can be exercised
 * without a web request - the page itself starts with Session::checkRight()
 * and Html::header(), which cannot run from CLI. The first version of this
 * report shipped with a self-join that MariaDB rejected outright
 * ("Not unique table/alias: 'glpi_contracts'"), reaching the browser as a
 * bare "An unexpected error occurred"; having the logic loadable on its own
 * is what makes that class of fault testable before deploying.
 *
 * Deliberately under inc/ and not report/: Glpi\Http\RequestRouterTrait
 * serves plugin PHP only from ajax/, front/ and report/, so a helper placed
 * here is not reachable over HTTP.
 */

use Glpi\DBAL\QueryExpression;

/**
 * CI types carrying their own `locations_id`, with whether the table also has
 * `is_template`. Four of them do not, and filtering a column that is not there
 * is a fatal error rather than a harmless extra - verified against
 * information_schema, not assumed.
 */
const SWCAT_DIRECT = [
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

/** Label for CIs with no location at all, kept distinct from a real root. */
const SWCAT_UNPLACED = '(unplaced)';

/**
 * Count one CI table by Location-tree root.
 *
 * The root comes from the first segment of `completename`. GLPI rewrites that
 * column on every tree write and regenerates descendants on rename, so it is
 * authoritative - and unlike matching an id, it rolls up from any depth. A CI
 * parked on `Local > EMEA > Amsterdam > Rack 3` counts as `Local`.
 *
 * @return array<string,int> root name => count
 */
function swcat_count_by_divider(string $table, bool $has_template): array
{
    /** @var DBmysql $DB */
    global $DB;

    $where = ['is_deleted' => 0];
    if ($has_template) {
        $where['is_template'] = 0;
    }
    // Entity scope is enforced in application code, never by the database, so
    // it has to be asked for explicitly on every query.
    $where += getEntitiesRestrictCriteria($table);

    $divider = new QueryExpression(
        sprintf(
            "SUBSTRING_INDEX(%s, ' > ', 1)",
            $DB->quoteName('glpi_locations.completename')
        ),
        'divider'
    );

    $rows = [];
    $iterator = $DB->request([
        'SELECT'    => [$divider, new QueryExpression('COUNT(*) AS ' . $DB->quoteName('cpt'))],
        'FROM'      => $table,
        'LEFT JOIN' => [
            'glpi_locations' => [
                'ON' => [
                    'glpi_locations' => 'id',
                    $table           => 'locations_id',
                ],
            ],
        ],
        'WHERE'     => $where,
        'GROUPBY'   => 'divider',
    ]);

    foreach ($iterator as $row) {
        $rows[$row['divider'] ?? SWCAT_UNPLACED] = (int) $row['cpt'];
    }

    return $rows;
}

/**
 * Count CIs of a linked itemtype by the divider of the CI they attach to.
 *
 * This is the join GLPI's search cannot always make: `SoftwareLicense` has no
 * Computer in its metacriteria list even though the link table exists, and
 * `Supplier` is only reachable in two hops while metacriteria cap at one.
 *
 * DISTINCT on the owning id, so a contract covering forty servers counts once
 * per divider rather than forty times. A contract spanning both sides appears
 * under each - that is deliberate, not double counting.
 *
 * @return array<string,int>
 */
function swcat_count_by_relation(
    string $table,
    bool $has_template,
    string $link_table,
    string $link_field
): array {
    /** @var DBmysql $DB */
    global $DB;

    $where = ["$table.is_deleted" => 0];
    if ($has_template) {
        $where["$table.is_template"] = 0;
    }
    $where += getEntitiesRestrictCriteria($table);

    $divider = new QueryExpression(
        sprintf(
            "SUBSTRING_INDEX(%s, ' > ', 1)",
            $DB->quoteName('glpi_locations.completename')
        ),
        'divider'
    );

    // The link row points at an arbitrary itemtype; only those carrying a
    // location can contribute a divider, so the candidate list is the direct
    // map.
    //
    // The owning table is excluded deliberately. Contract, Certificate and
    // SoftwareLicense each appear in SWCAT_DIRECT *and* own one of these
    // relation queries, so joining the candidate without excluding the owner
    // emits `FROM glpi_contracts INNER JOIN ... INNER JOIN glpi_contracts`
    // with no alias, and MariaDB rejects it: "Not unique table/alias:
    // 'glpi_contracts' (1066)". Aliasing would make it run, but a contract
    // linked to a contract is not a thing GLPI models, so skipping is both
    // the fix and the correct semantics.
    $located = [];
    foreach (SWCAT_DIRECT as $class => [$ci_table, $_tpl]) {
        if ($ci_table === $table) {
            continue;
        }
        $located[$class] = $ci_table;
    }

    $rows = [];
    foreach ($located as $class => $ci_table) {
        $iterator = $DB->request([
            'SELECT'    => [
                $divider,
                new QueryExpression(
                    'COUNT(DISTINCT ' . $DB->quoteName("$table.id") . ') AS ' . $DB->quoteName('cpt')
                ),
            ],
            'FROM'      => $table,
            'INNER JOIN' => [
                $link_table => [
                    'ON' => [
                        $link_table => $link_field,
                        $table      => 'id',
                    ],
                ],
                $ci_table   => [
                    'ON' => [
                        $ci_table   => 'id',
                        $link_table => 'items_id',
                        [
                            'AND' => [$link_table . '.itemtype' => $class],
                        ],
                    ],
                ],
            ],
            'LEFT JOIN' => [
                'glpi_locations' => [
                    'ON' => [
                        'glpi_locations' => 'id',
                        $ci_table        => 'locations_id',
                    ],
                ],
            ],
            'WHERE'     => $where,
            'GROUPBY'   => 'divider',
        ]);

        foreach ($iterator as $row) {
            $key = $row['divider'] ?? SWCAT_UNPLACED;
            // Summing across itemtypes can over-count an item linked to CIs of
            // two different types on the same side; accepted, and noted on the
            // page itself rather than silently.
            $rows[$key] = ($rows[$key] ?? 0) + (int) $row['cpt'];
        }
    }

    return $rows;
}

/**
 * Totals are computed here and not in the template on purpose: Twig discards
 * variables assigned inside a `for` loop once the loop ends, so accumulating a
 * column or grand total in the markup silently yields zero.
 *
 * @param array<string,array<string,int>> $rows
 * @return array{rows:array<string,array<string,int>>, row_totals:array<string,int>, col_totals:array<string,int>, grand:int}
 */
function swcat_with_totals(array $rows, array $dividers): array
{
    $row_totals = [];
    $col_totals = array_fill_keys($dividers, 0);
    $grand      = 0;

    foreach ($rows as $itemtype => $counts) {
        $row_totals[$itemtype] = array_sum($counts);
        $grand += $row_totals[$itemtype];
        foreach ($dividers as $d) {
            $col_totals[$d] += $counts[$d] ?? 0;
        }
    }

    return [
        'rows'       => $rows,
        'row_totals' => $row_totals,
        'col_totals' => $col_totals,
        'grand'      => $grand,
    ];
}


/**
 * Search-list URL filtered to one divider, for drill-down from a count.
 *
 * Two details that are easy to get wrong:
 *
 * 1. The search option id for `glpi_locations` is **not** the same on every
 *    itemtype - it is 3 on most, but **8 on Contract**. Autodetect it from
 *    rawSearchOptions() by matching the table, the way
 *    Provider::nbItemByFk() does, rather than hardcoding 3.
 *
 * 2. The searchtype must be `under`, not `equals`. The divider is a tree
 *    *root* and the CIs sit on descendants of it, so `equals` on a root
 *    returns zero rows - measured: 1363 software under `Local` returned 0 with
 *    `equals` and 1363 with `under`. This is exactly where the dashboard cards
 *    go wrong, since nbItemByFk hardcodes `equals`.
 *
 * Unplaced items are the exception: they are `locations_id = 0`, which is a
 * real exact match rather than a subtree.
 *
 * @return string|null null when the itemtype exposes no location search option
 */
function swcat_drilldown_url(string $class, ?int $root_id): ?string
{
    if (!class_exists($class)) {
        return null;
    }

    $so = null;
    foreach ((new $class())->rawSearchOptions() as $opt) {
        if (($opt['table'] ?? '') === 'glpi_locations') {
            $so = $opt['id'];
            break;
        }
    }
    if ($so === null) {
        return null;
    }

    $url = $class::getSearchURL(false);

    return $url . (str_contains($url, '?') ? '&' : '?') . Toolbox::append_params([
        'criteria' => [
            [
                'field'      => $so,
                'searchtype' => $root_id === null ? 'equals' : 'under',
                'value'      => $root_id ?? 0,
            ],
        ],
        'reset' => 'reset',
    ]);
}

/**
 * Unfiltered search-list URL for an itemtype, for the row label.
 *
 * Deliberately carries no location criterion. The row label means "all items
 * of this type", the cells mean "this type, in this divider" - so the label
 * must not silently inherit one column's filter once there is more than one
 * populated column.
 *
 * `reset=reset` clears any criteria the user left on that list previously;
 * without it GLPI restores their last search and the link appears to do
 * nothing.
 */
function swcat_itemtype_url(string $class): ?string
{
    if (!class_exists($class)) {
        return null;
    }

    $url = $class::getSearchURL(false);

    return $url . (str_contains($url, '?') ? '&' : '?') . Toolbox::append_params([
        'reset' => 'reset',
    ]);
}

/**
 * Gather everything the report renders.
 *
 * @param string[]|null $only Itemtype allowlist, or null for every type.
 * @return array{dividers:string[], direct:array, related:array, roots:array<int,string>}
 */
function swcat_gather_divider_report(?array $only = null): array
{
    /** @var DBmysql $DB */
    global $DB;

    $direct = [];
    foreach (SWCAT_DIRECT as $class => [$table, $has_template]) {
        if (!class_exists($class)) {
            continue;
        }
        // $only is the definition's itemtype allowlist; null means every type.
        if ($only !== null && !in_array($class, $only, true)) {
            continue;
        }
        $counts = swcat_count_by_divider($table, $has_template);
        if (array_sum($counts) > 0) {
            $direct[$class] = $counts;
        }
    }

    $related = [];
    foreach (
        [
            'Contract'        => ['glpi_contracts', true, 'glpi_contracts_items', 'contracts_id'],
            'Certificate'     => ['glpi_certificates', true, 'glpi_certificates_items', 'certificates_id'],
            'SoftwareLicense' => ['glpi_softwarelicenses', true, 'glpi_items_softwarelicenses', 'softwarelicenses_id'],
        ] as $class => [$table, $tpl, $link_table, $link_field]
    ) {
        $counts = swcat_count_by_relation($table, $tpl, $link_table, $link_field);
        if (array_sum($counts) > 0) {
            $related[$class] = $counts;
        }
    }

    // Column order: real roots alphabetically, unplaced always last so the eye
    // lands on it - it is the failure mode of the whole scheme.
    $dividers = [];
    foreach ([$direct, $related] as $set) {
        foreach ($set as $counts) {
            foreach (array_keys($counts) as $d) {
                $dividers[$d] = true;
            }
        }
    }
    $dividers = array_keys($dividers);
    sort($dividers);
    if (($i = array_search(SWCAT_UNPLACED, $dividers, true)) !== false) {
        unset($dividers[$i]);
        $dividers[] = SWCAT_UNPLACED;
        $dividers = array_values($dividers);
    }

    $roots   = [];
    $root_id = [];
    foreach ($DB->request([
        'SELECT' => ['id', 'name'],
        'FROM'   => 'glpi_locations',
        'WHERE'  => ['locations_id' => 0] + getEntitiesRestrictCriteria('glpi_locations'),
        'ORDER'  => 'name',
    ]) as $row) {
        $roots[(int) $row['id']]    = $row['name'];
        $root_id[$row['name']]      = (int) $row['id'];
    }

    // Drill-down target per cell. Only the direct table gets these: a
    // relationship count has no single-hop equivalent in the search engine
    // (it would need a metacriterion naming one specific linked itemtype,
    // while the count deliberately spans all of them).
    $links = [];
    foreach (array_keys($direct) as $class) {
        foreach ($dividers as $d) {
            $url = swcat_drilldown_url(
                $class,
                $d === SWCAT_UNPLACED ? null : ($root_id[$d] ?? null)
            );
            if ($url !== null) {
                $links[$class][$d] = $url;
            }
        }
    }

    // Row-label targets, for both tables: the plain list of that itemtype.
    $item_links = [];
    foreach ([...array_keys($direct), ...array_keys($related)] as $class) {
        $url = swcat_itemtype_url($class);
        if ($url !== null) {
            $item_links[$class] = $url;
        }
    }

    return [
        'dividers'   => $dividers,
        'direct'     => swcat_with_totals($direct, $dividers),
        'related'    => swcat_with_totals($related, $dividers),
        'roots'      => $roots,
        'links'      => $links,
        'item_links' => $item_links,
    ];
}
