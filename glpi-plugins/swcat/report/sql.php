<?php

/**
 * Renders one saved SQL report.
 *
 * Rows in `glpi_plugin_swcat_sqlreports`, saved from glpi-inv; each active row
 * is a Tools > Reports entry pointing here with `?id=N`. Running is in
 * ../inc/sql_report.php, where read-only is enforced; this file is rights
 * check, fetch, render - the same split as builder.php.
 */

use Glpi\Application\View\TemplateRenderer;

Session::checkRight(Report::$rightname, READ);

require_once Plugin::getPhpDir('swcat') . '/inc/sql_report.php';

/** @var DBmysql $DB */
global $DB;

$id = (int) ($_GET['id'] ?? 0);

$definition = null;
if ($id > 0 && $DB->tableExists(SWCAT_SQL_TABLE)) {
    foreach ($DB->request([
        'FROM'  => SWCAT_SQL_TABLE,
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
        . htmlescape(__('No such SQL report, or it is inactive.', 'swcat'))
        . '</div>';
    Html::footer();
    return;
}

$result = swcat_sql_run($DB, (string) $definition['query']);
swcat_sql_record_run($DB, (int) $definition['id'], $result);

TemplateRenderer::getInstance()->display('@swcat/sql.html.twig', [
    'name'      => $definition['name'],
    'comment'   => $definition['comment'],
    'query'     => $definition['query'],
    'error'     => $result['error'] ?? null,
    'columns'   => $result['columns'] ?? [],
    'rows'      => $result['rows'] ?? [],
    'truncated' => $result['truncated'] ?? false,
    'ms'        => $result['ms'] ?? 0,
    'max_rows'  => SWCAT_SQL_MAX_ROWS,
]);

Html::footer();
