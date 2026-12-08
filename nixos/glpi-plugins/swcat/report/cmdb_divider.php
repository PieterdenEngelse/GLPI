<?php

/**
 * CMDB first divider: Local vs Cloud.
 *
 * Shows what no dashboard card can: one aggregate spanning every CI type,
 * grouped by the root of the Location tree. `Provider::nbItemByFk()` groups by
 * a direct foreign key on one itemtype's own table, so it can neither roll a
 * location subtree up to its root nor combine itemtypes. Both are the whole
 * point of this page.
 *
 * Lives in `report/` because that is one of only three plugin directories from
 * which GLPI serves PHP — see Glpi\Http\RequestRouterTrait::getTargetFile(),
 * which requires `^/(ajax|front|report)/` and otherwise reinterprets the path
 * as a request into the plugin's `/public/`.
 *
 * All querying lives in ../inc/divider_data.php so it can be run from CLI
 * without a web request. This file is only rights check, data gathering and
 * render.
 */

use Glpi\Application\View\TemplateRenderer;

Session::checkRight(Report::$rightname, READ);

require_once Plugin::getPhpDir('swcat') . '/inc/divider_data.php';

Html::header(
    __('CMDB: Local vs Cloud', 'swcat'),
    '',
    'tools',
    'report'
);

// Keeps the standard report selector at the top, so this page sits in the
// same furniture as the eight built-in reports.
Report::title();

$data = swcat_gather_divider_report();

TemplateRenderer::getInstance()->display('@swcat/cmdb_divider.html.twig', [
    'dividers' => $data['dividers'],
    'direct'   => $data['direct'],
    'related'  => $data['related'],
    'roots'    => $data['roots'],
    'links'      => $data['links'],
    'item_links' => $data['item_links'],
    'unplaced' => SWCAT_UNPLACED,
]);

Html::footer();
