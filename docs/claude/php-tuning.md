# Session expiry: two php.ini keys, and the one that silently loses

GLPI has no session-duration setting of its own. That is the whole reason the
Logout tile exists: the figure everyone calls "the GLPI logout time" is PHP's,
and the figure GLPI does own, `login_remember_time`, is a cookie lifetime and
not a timeout.

Behind `GLPI_INV_PHP_WRITES`, pointed at `GLPI_INV_PHP_TUNING`. Same shape as
the nginx tuning file: one Nix file this app writes, imported by the system
config, applied by `nixos-rebuild switch` and never by the app — php.ini is a
read-only store path and PHP has no runtime settings interface, so there is no
apply-it-now at any price. `glpi::logout` owns it; the tile is its only reader.

Worth not undoing:

- **A key `glpi.nix`'s `php.buildEnv { extraConfig }` already sets cannot be
  written from here, and the failure would be silent.** The phpfpm module
  builds the pool's `-c` ini as `cat ${phpPackage}/etc/php.ini
  $phpOptionsPath`, then PHP scans `${phpPackage}/lib`, where `buildEnv` puts
  its own php.ini — and a scanned file is loaded last and wins. Measured by
  appending to a copy of this pool's real `-c` ini and reading it back through
  the pool's own php binary:

      session.gc_maxlifetime = 28800   ->  28800   (absent from extraConfig)
      memory_limit = 333M              ->  256M    (extraConfig sets it)
      session.cookie_httponly = 0      ->  On      (extraConfig sets it)

  So `Owner::Package` refuses those keys rather than writing a file that
  rebuilds clean and changes nothing. Corollary: do **not** tidy
  `session.gc_maxlifetime` into that `extraConfig`, which would turn the
  control into one of them.

- **`login_remember_time` is read and never written.** It is a row in
  `glpi_configs`, which GLPI manages — history, cache in `$CFG_GLPI` — so the
  rule in [db-access.md](db-access.md) sends it through GLPI's own code, and
  GLPI's API has no config write at any version (`getGlpiConfig` reads;
  nothing writes). The row carries a link into GLPI's General setup instead of
  a field. It is read over **v1** `getGlpiConfig`, not SQL: `getSafeConfig()`
  strips only the eight `Config::$undisclosedFields` secrets, and this is not
  one.

- **`session.gc_maxlifetime` has a 60-second floor.** PHP reads 0 as "eligible
  for collection immediately" and `CronTask::cronSession` reads the same 0 as
  "fall back to a week", so at 0 the two halves of one setting disagree about
  what was asked for.

## Every other setting: the PHP page (2026-12-03)

`glpi::php_ini` lists all of the pool's php.ini settings, live, and
`POST /api/php/ini/{name}` writes any of them into the same tuning file,
behind `GLPI_INV_PHP_INI_WRITES`. Worth not undoing:

- **Read by running the pool's own PHP.** `systemctl show phpfpm-glpi`
  gives the php-fpm binary and its `-c` ini; the `php` CLI beside it, with
  that ini, scans the same directory, so `ini_get_all()` is what the pool
  sees. Except six settings the CLI forces over every ini file
  (`CLI_FORCED`: `max_execution_time` reads 0 there while the pool runs
  600). Those are read from the ini files, falling back to PHP's built-in
  default. `get_cfg_var()` does not help: it shows the forced value too.
- **Ownership is read live, not hardcoded.** A key set in the scanned ini
  (glpi.nix's `extraConfig`) is "package" and refused, for the reason the
  section above measured. The Logout tile's keys are refused here and its
  writer refuses everything else, so neither flag reaches the other's
  settings. `PHP_INI_USER` (access 1) cannot be set in php.ini at all.
- **Values are checked for the two grammars they land in, not for meaning.**
  No control characters, no `''` or `${` (Nix), no `;` outside a fully
  double-quoted value (php.ini comment). PHP validates the meaning when it
  restarts, and reports a bad value in the journal.

## Pool settings: the Pools tile (2026-12-03)

`POST /api/php/pools/{name}` overrides the GLPI pool's own settings, behind
`GLPI_INV_FPM_WRITES`, as lines in the same tuning file:
`services.phpfpm.pools.glpi.settings."pm.max_children" = lib.mkForce "40";`
(hence the file's header is `{ lib, ... }:`). Worth not undoing:

- **`lib.mkForce` is required, not stylistic.** glpi.nix sets these as plain
  attributes of `settings`, and a second plain definition of the same key is
  a rebuild error. Unlike php.ini there is no silent loser here: the
  override always wins.
- **Only process management and request limits are editable** (`EDITABLE`
  in `glpi::fpm`). `user`, `group` and `listen*` are not: a change there
  cuts nginx off from PHP, and the way back needs a shell.
- **Combinations are checked against FPM's startup rules** on the live pool
  with every pending override applied: spare servers not above
  `pm.max_children`, min not above max, start between them. PHP-FPM refuses
  to start otherwise, which after a rebuild means GLPI is down.

---

Part of the guidance in [CLAUDE.md](../../CLAUDE.md).
