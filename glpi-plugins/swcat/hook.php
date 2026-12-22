<?php

/**
 * Hook callbacks for swcat.
 *
 * This file rather than setup.php: Plugin::doHookFunction() calls
 * self::includeHook($plugin_key), which includes <plugin_dir>/hook.php
 * (Plugin.php:2150). Defining the callback in setup.php happens to work,
 * because setup.php is already loaded by then, but hook.php is the contract.
 */

use Glpi\Dashboard\Filter;

/**
 * Register the "Software by category" card.
 *
 * The $cards parameter contradicts the hook's own documentation, which claims
 * the function "is called with no parameters" (Hooks.php:1053). It is not:
 * doHookFunction does `$ret = call_user_func($function, $ret)`, seeded from
 * null (Plugin.php:1859), so every registered plugin receives the previous
 * one's return value. A callback that ignored its argument and returned only
 * its own cards would silently drop the cards of any plugin registered ahead
 * of it.
 *
 * Grid.php merges this hook's result AFTER writing its own card list to the
 * cache (Grid.php:1720), so adding a card here needs no cache invalidation.
 */
function plugin_swcat_dashboard_cards($cards = null)
{
    $cards = is_array($cards) ? $cards : [];

    $cards['plugin_swcat_software_by_category'] = [
        // The same set the built-in "{Asset} by {Dropdown}" cards offer.
        'widgettype' => [
            'summaryNumbers',
            'multipleNumber',
            'pie',
            'donut',
            'halfpie',
            'halfdonut',
            'bar',
            'hbar',
        ],
        'itemtype' => 'Software',
        // Matches the built-in asset cards so this files under the same
        // heading in the card picker instead of a group of its own.
        'group'    => _n('Asset', 'Assets', Session::getPluralNumber()),
        'label'    => __('Software by category', 'swcat'),
        // Resolved by Provider::__callStatic at render time, not here: it
        // strips 'multipleNumber', splits the remainder on 'By', and hands
        // both itemtypes to nbItemByFk(). That method autodetects the search
        // option by matching SoftwareCategory::getTable() against
        // Software::rawSearchOptions() - landing on 62, the only entry whose
        // table is glpi_softwarecategories - then GROUPs BY the category id
        // and builds a drill-down URL for each slice. The method name IS the
        // implementation; there is deliberately nothing to write.
        //
        // Its LEFT JOIN means software at softwarecategories_id = 0 comes
        // back as a single slice labelled "without", which is what the whole
        // card will be until the categories and the RuleSoftwareCategory
        // rules exist.
        'provider' => 'Glpi\\Dashboard\\Provider::multipleNumberSoftwareBySoftwareCategory',
        'filters'  => Filter::getAppliableFilters(Software::getTable()),
    ];

    return $cards;
}

/**
 * ITEM_UPDATE, for Computer and every itemtype with a trigger (setup.php).
 * On a Computer: restore the status a stale-agent action set, once the agent
 * reports again - off unless switched on, see inc/status_restore.php. Then
 * glpi-inv's triggers for the itemtype, see inc/triggers.php.
 */
function plugin_swcat_item_updated(CommonDBTM $item): void
{
    if ($item instanceof Computer) {
        require_once __DIR__ . '/inc/status_restore.php';
        swcat_restore_status_on_inventory($item);
    }
    require_once __DIR__ . '/inc/triggers.php';
    swcat_triggers_fire($item, 'update');
}

/** ITEM_ADD for itemtypes with a trigger. */
function plugin_swcat_item_added(CommonDBTM $item): void
{
    require_once __DIR__ . '/inc/triggers.php';
    swcat_triggers_fire($item, 'add');
}

/** ITEM_PURGE for itemtypes with a trigger. */
function plugin_swcat_item_purged(CommonDBTM $item): void
{
    require_once __DIR__ . '/inc/triggers.php';
    swcat_triggers_fire($item, 'purge');
}
