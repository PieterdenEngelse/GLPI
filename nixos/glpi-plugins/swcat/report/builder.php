<?php

/**
 * Renders one saved report definition.
 *
 * Reports are rows in `glpi_plugin_swcat_reports`, not files.
 * plugin_init_swcat() registers one Tools > Reports entry per row pointing
 * here with `?id=N`, so adding a report takes an INSERT and no deployment —
 * which on this host also means no nixos-rebuild, since nothing new lands in
 * /nix/store.
 *
 * All querying is in ../inc/group_data.php so it can be run from CLI without a
 * web request; this file is rights check, fetch, render. See gl_report.md §6
 * for why that split exists — a self-join no one had executed once reached a
 * browser as a bare "An unexpected error occurred".
 */

use Glpi\Application\View\TemplateRenderer;

Session::checkRight(Report::$rightname, READ);

require_once Plugin::getPhpDir('swcat') . '/inc/group_data.php';

/** @var DBmysql $DB */
global $DB;

$id = (int) ($_GET['id'] ?? 0);

$definition = null;
if ($id > 0 && $DB->tableExists('glpi_plugin_swcat_reports')) {
    foreach ($DB->request([
        'FROM'  => 'glpi_plugin_swcat_reports',
        'WHERE' => ['id' => $id, 'is_active' => 1],
        'LIMIT' => 1,
    ]) as $row) {
        $definition = $row;
    }
}

Html::header($definition['name'] ?? __('Report', 'swcat'), '', 'tools', 'report');
Report::title();

if ($definition === null) {
    echo '<div class="alert alert-warning">'
        . htmlescape(__('No such report definition, or it is inactive.', 'swcat'))
        . '</div>';
    Html::footer();
    return;
}

$result = swcat_run_definition($definition);

if (isset($result['error'])) {
    echo '<div class="alert alert-danger">' . htmlescape($result['error']) . '</div>';
    Html::footer();
    return;
}

TemplateRenderer::getInstance()->display('@swcat/grouped.html.twig', $result);

Html::footer();
