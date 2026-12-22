# GLPI 12.0.1 - IT asset management and helpdesk. Loopback only.
#
# nixpkgs has neither a `glpi` package nor a `services.glpi` module - checked
# with builtins.hasAttr against this machine's own pkgs and options, not by
# guessing from `nix search` suggestions - so both are defined here.
#
# The whole design rests on one upstream detail. GLPI normally writes inside
# its own source tree, which /nix/store forbids. But
# src/Glpi/Application/SystemConfigurator.php defines every path constant as:
#
#   if (!defined($name) && ($value = getenv($name)) !== false) define($name, $value);
#
# so each one can be pointed at /var/lib/glpi instead. Setting GLPI_VAR_DIR is
# enough for most of them: _cache, _log, _sessions, _tmp and the rest default
# to '{GLPI_VAR_DIR}/...' and GLPI creates them itself on first run. Only
# config, files and marketplace need naming explicitly.
#
# Install is NOT automatic, and deliberately so: creating the schema is a
# one-time action with a destructive --force variant, not something a rebuild
# should ever do on its own. After the first rebuild, run EXACTLY this:
#
#   sudo -u glpi glpi-console database:install \
#     --db-name=glpi --db-user=glpi --db-password= --no-interaction
#
# `--db-password=` with an EMPTY VALUE is required and is not a typo. The
# account uses unix_socket auth and has no password (see services.mysql
# below), but GLPI validates the option itself and rejects a NULL value:
# omitting it fails with "--db-password option value cannot be null." and
# --no-interaction means it cannot prompt for one. An empty string passes
# validation, and MariaDB then ignores it entirely because authentication is
# by OS user - which `sudo -u glpi` satisfies.
#
# --no-interaction is worth keeping for a reason unrelated to prompts: it
# makes an accidental RE-run refuse instead of acting. Both of GLPI's
# confirmation prompts default to Yes, including "Do you want to reconfigure
# database?", which overwrites a working install. Non-interactively that
# branch is skipped and execute() returns ERROR_DB_CONFIG_ALREADY_SET,
# so clobbering requires typing --reconfigure or --force on purpose.
#
# --no-telemetry is NOT needed: install/empty_data.php registers the
# telemetry crontask with state => CronTask::STATE_DISABLE, so a fresh
# install has it off already. Change it later under
# Setup > Automatic actions > telemetry; it is just that task's state column.
#
# Then log in at http://localhost:8080 with glpi/glpi and CHANGE THAT
# PASSWORD - GLPI ships four accounts with published defaults (glpi, tech,
# normal, post-only). Disable or delete the ones you do not need.
{ config, lib, pkgs, inputs, ... }:

let
  cfg = config.services.glpi;

  # PHP comes from the `nixpkgs-php` input, NOT from `pkgs`. The system's main
  # nixpkgs pin carries php 8.4.26, which is vulnerable to CVE-2026-109618
  # (CVSS 9.8, RCE) and CVE-2026-109619 (CVSS 9.2, RCE, actively exploited and
  # in CISA's KEV catalog). Both are interpreter bugs, so no GLPI version can
  # avoid them - only a newer PHP can. See the comment on the input in
  # flake.nix for why the whole system was not moved forward instead.
  #
  # Everything else here - nginx, mariadb - still comes from `pkgs`. Mixing two
  # nixpkgs revisions in one closure is fine; they simply do not interact.
  phpPkgs = inputs.nixpkgs-php.legacyPackages.${pkgs.stdenv.hostPlatform.system};

  glpi = pkgs.stdenvNoCC.mkDerivation (finalAttrs: {
    pname = "glpi";
    version = "12.0.1";

    # The RELEASE TARBALL, not a git checkout: it ships vendor/ already
    # populated. A git source would need `composer install`, which cannot run
    # in a sandboxed build without vendoring the entire dependency tree first.
    src = pkgs.fetchurl {
      url = "https://github.com/glpi-project/glpi/releases/download/${finalAttrs.version}/glpi-${finalAttrs.version}.tgz";
      hash = "sha256-v4mhvkDqduTnpqXOqP0kydgi+rg+TpBRn/DI0GLxMpE=";
    };

    dontBuild = true;
    dontFixup = true;

    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -r . $out/
      runHook postInstall
    '';

    # The one dashboard card GLPI will not register for itself: software
    # grouped by software category. See plugins/swcat/setup.php for why it is
    # missing upstream and plugins/swcat/hook.php for why the card needs no
    # provider code.
    #
    # It goes in $out/plugins/ - the SECOND entry of GLPI_PLUGINS_DIRECTORIES,
    # after GLPI_MARKETPLACE_DIR - and deliberately not into the marketplace
    # directory under stateDir. Plugin::load() reads both, but a plugin found
    # beneath GLPI_MARKETPLACE_DIR is flagged marketplace-managed
    # (Plugin.php:1653) and offered update and delete buttons that cannot work
    # against a /nix/store path. Shipping it inside the package also keeps it
    # declarative: no systemd-tmpfiles copy into state to drift or go stale.
    #
    # GLPI never writes into a plugin directory it did not install from the
    # marketplace, and Plugin::registerPluginAutoloader() guards its PSR-4
    # registration with is_dir($plugin_dir . '/src/'), so a read-only plugin
    # of two files and no src/ is fine.
    #
    # Installing is still a one-time manual step, because plugin state is a
    # row in glpi_plugins and not a file on disk:
    #
    #   sudo -u glpi glpi-console plugin:install swcat
    #   sudo -u glpi glpi-console plugin:activate swcat
    #
    # Then add the card to a dashboard: Assets group, "Software by category".
    # A recursive copy rather than per-file installs: the plugin now spans
    # setup.php, hook.php, report/ (the Tools > Reports page) and templates/
    # (its Twig), and GLPI resolves `@swcat/...` templates by scanning
    # <plugin>/templates, so the layout has to be preserved verbatim.
    postInstall = ''
      mkdir -p $out/plugins/swcat
      cp -r ${./glpi-plugins/swcat}/. $out/plugins/swcat/
      chmod -R a+rX $out/plugins/swcat

      # CMDB relation groups at the top of the icon picker (Setup > Asset
      # definitions, Setup > Dropdowns > Dropdown definition). The picker
      # groups by Tabler's categories, which sort by appearance; this adds
      # eleven groups that sort by the relation a CI plays, ahead of them.
      # A frontend file, not a table GLPI manages, so nothing derived breaks.
      # --replace-fail makes a GLPI upgrade that moves this line fail the
      # build instead of silently dropping the groups.
      substituteInPlace $out/public/js/modules/Form/WebIconSelector.js \
        --replace-fail '        icons.sort((a, b) => a.text.localeCompare(b.text));' \
        "$(cat ${./glpi-icon-relations.js})"

      # Icon aliases for the CMDB names Tabler lacks (vm, firewall, rack,
      # cluster, ethernet), appended to every variant GLPI may serve -
      # Html.php picks the .rtl one for right-to-left sessions, and the .min
      # ones exist beside both.
      for f in tabler.css tabler.min.css tabler.rtl.css tabler.rtl.min.css; do
        cat ${./glpi-icon-aliases.css} >> $out/public/lib/$f
      done
    '';

    meta = {
      description = "IT asset management, issue tracking and service desk";
      homepage = "https://glpi-project.org/";
      license = lib.licenses.gpl3Plus;
      platforms = lib.platforms.linux;
    };
  });

  # php84 pinned explicitly rather than `php`: GLPI 12 requires >= 8.3 and
  # GLPI targets the 8.3/8.4 lines. 8.5 would be ahead of what upstream tests.
  #
  # `enabled ++` and not a bare list - dom, filter, libxml, simplexml,
  # tokenizer, session, openssl, zlib, ctype, hash, iconv and json are already
  # in nixpkgs' default set, and replacing it wholesale would silently drop the
  # ones GLPI needs.
  php = phpPkgs.php84.buildEnv {
    extensions =
      { all, enabled }:
      enabled
      ++ (with all; [
        bcmath
        curl
        gd
        intl
        mbstring
        mysqli
        opcache
        zip # plugin and marketplace archives
        bz2 # also marketplace: GLPI's own requirements check reports
        # "Following extensions are not present: bz2" without it
        exif # image metadata on uploaded documents
        ldap # directory authentication; harmless if unused
        apcu # GLPI's preferred local cache backend
      ]);

    extraConfig = ''
      memory_limit = 256M
      upload_max_filesize = 100M
      post_max_size = 100M
      max_execution_time = 600

      ; Comments here MUST use ';' - php.ini dropped '#' in PHP 7, so a '#'
      ; line is parsed as a setting and any quote in it is a syntax error.
      ;
      ; mysqli resolves 'localhost' to a socket, and NixOS does not put
      ; MariaDB's where PHP looks by default. Without this GLPI fails to
      ; reach the database at install time.
      mysqli.default_socket = /run/mysqld/mysqld.sock

      ; GLPI's status page warns loudly if PHP has no timezone.
      date.timezone = "${config.time.timeZone}"

      session.cookie_httponly = 1
      session.cookie_samesite = "Lax"
    '';
  };

  # Handed to php-fpm, to the cron unit and to the console wrapper. All three
  # must agree: a console run with different paths would write a config_db.php
  # the web process cannot see.
  glpiEnv = {
    GLPI_CONFIG_DIR = "${cfg.stateDir}/config";
    GLPI_VAR_DIR = "${cfg.stateDir}/files";
    GLPI_MARKETPLACE_DIR = "${cfg.stateDir}/marketplace";
  };

  # bin/console with the environment already set, so routine administration is
  # `sudo -u glpi glpi-console <cmd>` instead of a line of exports.
  glpi-console = pkgs.writeShellScriptBin "glpi-console" ''
    ${lib.concatStringsSep "\n" (lib.mapAttrsToList (n: v: "export ${n}=${lib.escapeShellArg v}") glpiEnv)}
    exec ${php}/bin/php ${cfg.package}/bin/console "$@"
  '';
in
{
  # The box's local CA signs GLPI's certificate (see glpi-cert below).
  imports = [ ./local-ca.nix ];

  options.services.glpi = {
    enable = lib.mkEnableOption "GLPI asset management and service desk";

    package = lib.mkOption {
      type = lib.types.package;
      default = glpi;
      defaultText = lib.literalExpression "the GLPI 12.0.1 release tarball, built in this file";
      description = ''
        The GLPI source tree. Exposed so it can be built and inspected on its
        own (`nix build .#nixosConfigurations.nixos.config.services.glpi.package`)
        rather than only as part of the system closure.
      '';
    };

    port = lib.mkOption {
      type = lib.types.port;
      default = 8080;
      description = "Port nginx serves GLPI on, bound to 127.0.0.1 only.";
    };

    hostname = lib.mkOption {
      type = lib.types.str;
      default = "${config.networking.hostName}.local";
      defaultText = lib.literalExpression ''"\${config.networking.hostName}.local"'';
      description = ''
        The name clients use to reach this server, and the name the TLS
        certificate is issued for. A `.local` name resolves over mDNS, which
        needs services.avahi.publish enabled - avahi only ANSWERS for other
        hosts' names by default, it does not announce its own.
      '';
    };

    lan = {
      enable = lib.mkEnableOption ''
        serving GLPI to the local network over HTTPS, in addition to the
        plain-HTTP loopback listener. Opens the firewall port
      '';

      port = lib.mkOption {
        type = lib.types.port;
        default = 443;
        description = "HTTPS port for LAN access.";
      };

      tlsDir = lib.mkOption {
        type = lib.types.path;
        default = "/var/lib/glpi-tls";
        description = ''
          Where GLPI's server certificate and its key are kept. Deliberately
          NOT in the Nix store: everything there is world-readable, which is
          fine for the certificate and unacceptable for the private key.
        '';
      };

      caFile = lib.mkOption {
        type = lib.types.path;
        default = "/var/lib/local-ca/ca.pem";
        readOnly = true;
        description = ''
          The trust anchor to hand every client: the box's local CA
          (./local-ca.nix), which signs GLPI's certificate. Not the server
          certificate itself - that is renewed on its own, the CA is not.
        '';
      };
    };

    logReaders = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "pde" ];
      description = ''
        Users granted read access to GLPI's log directory
        (`''${stateDir}/files/_log`), via POSIX ACLs.

        Empty by default, and deliberately narrow when not. GLPI's state dir
        is 0750 glpi:glpi because `config/config_db.php` holds the database
        credentials AND the encryption key, so adding a user to the `glpi`
        GROUP would hand them both. These ACLs instead give traversal only
        (`x`, not `r`) on the two parent directories - so the user can reach
        `_log` and still cannot list or read anything else under them.

        The fourth rule is a DEFAULT acl, which is what makes it hold for
        logs GLPI has not created yet. Without it the grant covers only the
        files that existed when the rule last ran, and a log that first
        appears next week is unreadable for no visible reason.

        Used by glpi-inv's Logs page, which reads access-errors.log and
        api.log. Note this lets a non-root user read what GLPI logged,
        bypassing the `system_logs` right and the re-authentication GLPI
        requires for its own viewer - which is the cost of the grant and the
        reason it is opt-in.
      '';
    };

    initFileUser = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "pde";
      description = ''
        The user glpi-inv runs as, if it should keep MariaDB system
        variables across restarts. Null (the default) sets nothing up.

        When set, this creates /var/lib/glpi-inv-init/persist.sql, owned by
        that user, and points MariaDB's `init-file` at it, so a value set
        through glpi-inv is replayed before any client connects. Point
        glpi-inv's GLPI_INV_INIT_FILE at the same path.

        The directory and the `init-file` setting are switched on together
        deliberately: mysqld that cannot open its init-file does not start -
        it logs "Can't create/write to file", aborts, and exits 1.
      '';
    };

    stateDir = lib.mkOption {
      type = lib.types.path;
      default = "/var/lib/glpi";
      description = ''
        Writable root for config, files and marketplace. The GLPI source stays
        read-only in the store; everything mutable lives here.
      '';
    };

    # Off by default: it writes GLPI's users from a directory, so an install
    # must ask for it. Until 2026-12-09 it was unconditional on this laptop
    # only, which left the published module without it - and `just deploy`'s
    # install step then copied that module over the live one and removed the
    # sync (2026-12-08 14:23, glpi.nix.bak-20261208-142335).
    ldapSync = {
      enable = lib.mkEnableOption ''
        a nightly `glpi-console ldap:synchronize_users --only-update-existing`:
        refreshes the LDAP users already in GLPI (name, email, phone, groups)
        from one of GLPI's LDAP directories. New users still arrive by logging
        in or by an import, never by this job'';

      serverId = lib.mkOption {
        type = lib.types.ints.positive;
        default = 1;
        description = ''
          The id of the LDAP directory in GLPI (Setup > Authentication > LDAP
          directories) to synchronize from.
        '';
      };

      schedule = lib.mkOption {
        type = lib.types.str;
        default = "*-*-* 03:00:00";
        description = "When to run, as a systemd OnCalendar expression.";
      };
    };
  };

  config = lib.mkIf cfg.enable {
    users.users.glpi = {
      isSystemUser = true;
      group = "glpi";
      home = cfg.stateDir;
    };
    users.groups.glpi = { };

    # 0750: the config dir holds config_db.php with the database credentials
    # and the encryption key, so it must not be world-readable.
    systemd.tmpfiles.rules = [
      "d ${cfg.stateDir} 0750 glpi glpi -"
      "d ${cfg.stateDir}/config 0750 glpi glpi -"
      "d ${cfg.stateDir}/files 0750 glpi glpi -"
      "d ${cfg.stateDir}/marketplace 0750 glpi glpi -"
      # Created here rather than left to GLPI: an ACL cannot be set on a path
      # that does not exist, and GLPI only makes _log on its first write.
      "d ${cfg.stateDir}/files/_log 0750 glpi glpi -"
    ]
    ++ lib.concatMap (u: [
      # Traversal only on the parents - x without r. Reaching _log must not
      # imply reading config/.
      "a+ ${cfg.stateDir} - - - - u:${u}:x"
      "a+ ${cfg.stateDir}/files - - - - u:${u}:x"
      "a+ ${cfg.stateDir}/files/_log - - - - u:${u}:rX"
      # Default ACL: applies to logs GLPI creates later.
      "a+ ${cfg.stateDir}/files/_log - - - - d:u:${u}:r"
    ]) cfg.logReaders
    ++ lib.optionals (cfg.initFileUser != null) [
        # The startup file glpi-inv keeps system variables in, replayed by
        # MariaDB's init-file below. Owned by initFileUser because the dashboard runs
        # as that user and rewrites this file; readable by the mysql group because
        # mysqld is what replays it.
        #
        # The `f` rule is not decoration. An init-file mysqld cannot open does
        # not degrade to "no settings applied": it logs
        # "Can't create/write to file ... (Errcode: 2)", then "Aborting", and
        # exits 1. Pointing MariaDB at a path that does not exist yet means the
        # database does not come up.
        #
        # /var/lib and not /home: mysql.service runs ProtectHome=yes, so the
        # server cannot see anything under /home whatever its mode says.
        "d /var/lib/glpi-inv-init 0750 ${cfg.initFileUser} mysql -"
        #
        # 0644 user:primary-group and not 0640 user:mysql, which is what this rule asked
        # for until the first write proved it could not hold. The app rewrites
        # the file by rename, so the replacement gets the user's primary group,
        # and that user is not a member of mysql - it cannot restore that group even if
        # it tried. init_file.rs then forces 0644 deliberately, because a mode
        # mysqld cannot read does not degrade gracefully: it aborts startup.
        #
        # `f` adjusts an existing file's mode as well as creating a missing one
        # (measured: systemd-tmpfiles --create took a 0644 file to 0640 and
        # left its contents alone), so the old rule did not merely describe the
        # wrong state - it reimposed it at every boot, for the app to undo at
        # the next write. Both modes are readable by mysqld, so the flip-flop
        # broke nothing and simply left two components disagreeing for ever.
        #
        # The confinement is the directory's 0750 above, not this mode: with
        # others denied at the directory, the file's world-read bit reaches
        # nobody.
        "f /var/lib/glpi-inv-init/persist.sql 0644 ${cfg.initFileUser} ${config.users.users.${cfg.initFileUser}.group} -"
    ];

    # No password anywhere: ensureUsers creates the account with MariaDB's
    # unix_socket plugin, so the glpi OS user authenticates by being that user
    # over the local socket. That is why `database:install` below is given no
    # --db-password.
    services.mysql = {
      enable = true;
      package = pkgs.mariadb;

      # GLPI reaches MariaDB over the unix socket and nothing here needs TCP -
      # but nixpkgs' mysql module sets no bind-address at all (it defines only
      # datadir and `port = mkDefault 3306` under settings.mysqld), so MariaDB
      # falls back to its own default and listens on 0.0.0.0:3306.
      #
      # Nothing could reach it: the firewall accepts only 443/tcp and
      # 5353/udp. But that made the firewall the ONLY thing in the way, and an
      # open port on every interface is a poor thing to leave resting on one
      # control - any later allowedTCPPorts edit, or a disabled firewall, and
      # the database is on the LAN.
      #
      # Note the listener was never a credential exposure on its own: the glpi
      # account authenticates with the unix_socket plugin, which needs a peer
      # credential the kernel supplies only over a local socket, so it cannot
      # authenticate over TCP at all. That protection ends the moment any
      # password-authenticated account exists, which is exactly the kind of
      # change nobody revisits a bind-address for.
      #
      # Loopback rather than skip-networking: equally unreachable off-host,
      # and it leaves loopback TCP available for ad-hoc tooling instead of
      # removing a capability that is not in the way.
      #
      # BOTH loopbacks, and the second one is the point. `getent ahosts
      # localhost` on this machine returns ::1 FIRST, so a client told to
      # connect to "localhost" over TCP tries v6 before v4. Binding only
      # 127.0.0.1 leaves the likeliest use of this listener - `-h localhost`
      # from some ad-hoc tool - getting ECONNREFUSED on its first attempt,
      # which reads as "the database is down" rather than "wrong family".
      # Clients that fall back to v4 are fine; not all do.
      #
      # A single IPv4 bind-address does not merely add v4 - it DROPS the v6
      # bind. MariaDB was answering on [::]:3306 before this was set, and
      # checking only the v4 line after a change under-reports what happened.
      #
      # Comma-separated, verified against this build rather than the docs:
      # `mariadbd --help --verbose` says "IP address to bind to. Several
      # addresses may be specified, separated by a comma (,)."
      #
      # The coherent alternatives are both loopbacks or skip-networking.
      # v4-only is the one option with no rationale behind it.
      settings.mysqld.bind-address = "127.0.0.1,::1";

      # Replayed before any client can connect, so GLPI never sees the
      # pre-init values. This is the ONLY way a SET GLOBAL survives a restart
      # on this host: MariaDB has no SET PERSIST and no mysqld-auto.cnf (that
      # is MySQL 8), and a drop-in cannot be used because mysqld runs
      # --defaults-file=/etc/my.cnf, which replaces the whole search path.
      #
      # It covers only what SET GLOBAL can set. A startup-only variable still
      # belongs in settings.mysqld above, which is read earlier and is the
      # only thing that can set it at all.
      #
      # glpi-inv owns the file's contents and rewrites it whole; point
      # GLPI_INV_INIT_FILE at this same path. A statement that fails here
      # does not stop the server, but the rest of the file is then skipped -
      # which is why the app validates every value against the running server
      # before writing it.
      settings.mysqld.init-file = lib.mkIf (cfg.initFileUser != null) "/var/lib/glpi-inv-init/persist.sql";


      ensureDatabases = [ "glpi" ];
      ensureUsers = [
        {
          name = "glpi";
          ensurePermissions = {
            "glpi.*" = "ALL PRIVILEGES";
          };
        }
      ];
    };

    services.phpfpm.pools.glpi = {
      user = "glpi";
      group = "glpi";
      phpPackage = php;
      phpEnv = glpiEnv;
      settings = {
        "listen.owner" = config.services.nginx.user;
        "listen.group" = config.services.nginx.group;
        "pm" = "dynamic";
        "pm.max_children" = 32;
        "pm.start_servers" = 2;
        "pm.min_spare_servers" = 2;
        "pm.max_spare_servers" = 4;
        # Ends any request after an hour and frees its worker. Without it a
        # stuck request held a worker for ever: php.ini's max_execution_time
        # does not count time waiting on the database (Linux), and nginx's
        # fastcgi_read_timeout only hangs up on the browser. With 32 workers,
        # 32 stuck requests - long SQL reports opened together, say - stop
        # GLPI for everyone. Matches fastcgi_read_timeout 3600s in
        # /etc/nixos/nginx-tuning.nix, and so caps a SQL report (which has no
        # query limit of its own) at an hour. The MariaDB query itself may run
        # on after the worker is killed, until the server next writes to the
        # closed connection; KILL it in MariaDB if it matters.
        "request_terminate_timeout" = "3600s";
        # Without this, a PHP fatal goes only to GLPI's own log and the journal
        # shows a bare 502.
        "catch_workers_output" = true;
      };
    };

    # The certificate is generated AT RUNTIME, not in a derivation. Anything
    # built by Nix lands in /nix/store, which is world-readable - fine for the
    # certificate, fatal for the private key. So a oneshot unit creates both
    # under lan.tlsDir.
    #
    # It is a SERVER certificate signed by the box's local CA (CA:FALSE,
    # serverAuth), not a self-signed one. The old self-signed certificate was
    # CA:TRUE and the server's own at once: curl and the agent accepted that,
    # rustls - glpi-inv's TLS library - refuses it (CaUsedAsEndEntity).
    # Clients now trust the CA (lan.caFile), so this certificate can be
    # re-issued without touching them: when missing, when not signed by the
    # current CA (which also replaces the old self-signed one), or within 30
    # days of expiry - checked on every boot and every switch.
    #
    # before = nginx: nginx refuses to start when ssl_certificate points at a
    # file that does not exist, so on the very first boot the ordering is the
    # difference between a working server and a failed unit.
    systemd.services.glpi-cert = lib.mkIf cfg.lan.enable {
      description = "Issue GLPI's TLS certificate from the local CA";
      wantedBy = [ "multi-user.target" ];
      requires = [ "local-ca.service" ];
      after = [ "local-ca.service" ];
      before = [ "nginx.service" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      path = [ pkgs.openssl pkgs.coreutils pkgs.systemd ];
      script = ''
        set -eu
        dir=${cfg.lan.tlsDir}
        ca=$(dirname ${cfg.lan.caFile})
        install -d -m 0755 "$dir"

        if [ -f "$dir/cert.pem" ] && [ -f "$dir/key.pem" ] \
           && openssl verify -CAfile "$ca/ca.pem" "$dir/cert.pem" >/dev/null 2>&1 \
           && openssl x509 -in "$dir/cert.pem" -noout -checkend 2592000 >/dev/null; then
          echo "certificate valid, leaving it alone"
        else
          umask 077
          # subjectAltName is NOT optional. Browsers and the agent's OpenSSL
          # both ignore CN entirely and match on SAN only.
          openssl req -new -newkey rsa:3072 -sha256 -nodes \
            -keyout "$dir/key.pem.new" -out "$dir/req.pem" \
            -subj "/CN=${cfg.hostname}"
          printf '%s\n' \
            "basicConstraints=critical,CA:FALSE" \
            "keyUsage=critical,digitalSignature,keyEncipherment" \
            "extendedKeyUsage=serverAuth" \
            "subjectAltName=DNS:${cfg.hostname},DNS:${config.networking.hostName}" \
            > "$dir/ext.cnf"
          # 825 days, renewed automatically 30 days before the end.
          openssl x509 -req -in "$dir/req.pem" -sha256 -days 825 \
            -CA "$ca/ca.pem" -CAkey "$ca/ca-key.pem" -CAcreateserial \
            -CAserial "$dir/ca.srl" -extfile "$dir/ext.cnf" \
            -out "$dir/cert.pem.new"
          mv "$dir/key.pem.new" "$dir/key.pem"
          mv "$dir/cert.pem.new" "$dir/cert.pem"
          rm -f "$dir/req.pem" "$dir/ext.cnf"
          # A running nginx keeps the old certificate until reloaded. At
          # boot it is not running yet (this unit is ordered before it);
          # --no-block, because waiting here for a job ordered after this
          # unit would deadlock.
          if systemctl is-active --quiet nginx; then
            systemctl reload --no-block nginx
          fi
        fi

        # Enforced on EVERY run, deliberately outside the branch above.
        # An install that already has a key from a previous version of
        # this unit must have its mode corrected too, and a oneshot that
        # only fixed permissions it had just created would leave such a
        # key unreadable by nginx forever.

        # cert.pem is public, like every server certificate; clients are
        # handed the CA, lan.caFile, not this file.
        chmod 0644 "$dir/cert.pem"

        # key.pem is 0640 root:nginx, NOT 0600 root. The obvious reasoning -
        # "nginx's master runs as root, so root-only is enough" - is wrong on
        # NixOS: the generated nginx.service sets User=nginx for the WHOLE
        # unit, including the ExecStartPre that runs `nginx -t`. That test
        # opens the key as the nginx user and fails with
        #
        #   nginx: [emerg] cannot load certificate key ".../key.pem":
        #   BIO_new_file() failed (SSL: ... Permission denied ...)
        #
        # which aborts the start; after a few restarts systemd gives up with
        # start-limit-hit. Group-read for nginx and nothing wider is the fix.
        # The directory stays 0755 so nginx can traverse it.
        chown root:${config.services.nginx.group} "$dir/key.pem"
        chmod 0640 "$dir/key.pem"
      '';
    };

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.lan.enable [ cfg.lan.port ];

    services.nginx = {
      enable = true;
      recommendedGzipSettings = true;
      recommendedOptimisation = true;
      recommendedTlsSettings = true;
      virtualHosts."glpi" = {
        # ONE vhost with two listeners, not two vhosts: the locations below
        # are the routing rules for GLPI and must not be allowed to drift
        # between a local and a LAN copy.
        #
        # The loopback listener stays plain HTTP and is always present - it is
        # how this machine itself reaches GLPI, and 127.0.0.1 cannot be
        # reached from the network whatever the firewall says. The TLS
        # listener is the one that needs both an open port and a certificate.
        listen = [
          {
            addr = "127.0.0.1";
            port = cfg.port;
          }
        ]
        # BOTH families, and the second one is not symmetry for its own sake.
        #
        # avahi publishes an A *and* an AAAA for this host, so `nixos.local`
        # resolves to either. A v4-only listener survives on this machine only
        # because configuration.nix sets `nssmdns4` and not `nssmdns6`, so the
        # local resolver never returns the AAAA. A client that does mDNS
        # natively and dual-stack - Windows and macOS both do - can get the
        # AAAA and hit a connection refused against a name that resolved
        # perfectly. Untestable from the server, because the server is the one
        # host configured not to ask.
        #
        # Costs no certificate work: the cert carries DNS names and no IP SAN,
        # so it covers either family. allowedTCPPorts covers both already.
        ++ lib.optionals cfg.lan.enable [
          {
            addr = "0.0.0.0";
            port = cfg.lan.port;
            ssl = true;
          }
          {
            addr = "[::]";
            port = cfg.lan.port;
            ssl = true;
          }
        ];

        # addSSL, even though the listen entry above already says ssl = true.
        # Setting the listener is NOT enough: nginx/default.nix derives
        #   hasSSL = onlySSL || addSSL || forceSSL
        # and emits ssl_certificate only under that flag, so without this the
        # generated config has `listen 0.0.0.0:443 ssl` and no certificate at
        # all - nginx then refuses to start. Found by grepping the generated
        # nginx.conf for ssl_certificate and getting nothing back.
        #
        # addSSL and not forceSSL: forceSSL filters the listen list down to
        # the TLS entries (hostListen, same file) and would silently delete
        # the loopback HTTP listener, plus redirect it to a hostname that
        # 127.0.0.1 is not. An explicit `listen` list is otherwise passed
        # through verbatim, so both entries survive.
        addSSL = cfg.lan.enable;

        # Paths, not store contents: these files are generated at runtime by
        # glpi-cert.service above. Referring to them by path is what keeps the
        # private key out of the world-readable store.
        sslCertificate = lib.mkIf cfg.lan.enable "${cfg.lan.tlsDir}/cert.pem";
        sslCertificateKey = lib.mkIf cfg.lan.enable "${cfg.lan.tlsDir}/key.pem";

        root = "${cfg.package}/public";

        locations."/" = {
          tryFiles = "$uri /index.php$is_args$args";
          index = "index.php";
        };

        # priority MATTERS here. nginx tries regex locations in the order they
        # appear in the generated file, taking the FIRST match - and without
        # explicit priorities the module emitted `~ \.php$` (the 404 below)
        # BEFORE this block, so every request to /index.php returned 404 and
        # GLPI never ran at all. Caught by reading the generated nginx.conf,
        # not by any build or eval error. Lower number = emitted earlier.
        locations."~ ^/index\\.php$".priority = 500;
        locations."~ ^/index\\.php$".extraConfig = ''
          fastcgi_pass unix:${config.services.phpfpm.pools.glpi.socket};
          fastcgi_split_path_info ^(.+\.php)(/.*)$;
          include ${pkgs.nginx}/conf/fastcgi_params;
          fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;
          fastcgi_param DOCUMENT_ROOT $document_root;
          fastcgi_param PATH_INFO $fastcgi_path_info;
        '';

        # nginx's own counters, which glpi-inv's /perf/nginx page reads.
        #
        # An EXACT match, and that matters twice. nginx resolves `=` ahead of
        # every regex and prefix, so this cannot be shadowed by the blocks
        # either side of it and needs no `priority` the way the fastcgi block
        # above does. And glpi-inv finds the path by scanning the generated
        # config for the `location` line enclosing `stub_status`, accepting
        # only literal forms - a regex location is read as "not findable" and
        # the counters panel would stay hidden with nothing to say why.
        #
        # Loopback only. The vhost's other listener is 0.0.0.0:443 and
        # connection counts are not something to publish to the LAN; glpi-inv
        # reaches this from 127.0.0.1, so it gets the 200.
        locations."= /nginx_status".extraConfig = ''
          stub_status;
          allow 127.0.0.1;
          deny all;
        '';

        # There is deliberately NO `location ~ \.php$ { return 404; }` here.
        #
        # It looks like sensible defence-in-depth and it breaks GLPI outright.
        # GLPI 12 still addresses its legacy entry points by .php URL - the
        # login form posts to /front/login.php - but those are ROUTES handled
        # by public/index.php, not files on disk. nginx tries regex locations
        # before the `location /` prefix, so such a block matches first and
        # returns 404 before try_files can reach the front controller. The
        # symptom is a login page that renders perfectly and then 404s the
        # moment you submit it.
        #
        # Nothing is lost by its absence: the fastcgi block above matches
        # ONLY the exact path /index.php, and index.php is the sole .php file
        # in public/, so no other file can reach the interpreter.
      };
    };

    # GLPI's scheduler. front/cron.php rather than a bin/console command
    # because GLPI 12 ships no cron console command - checked, the only thing
    # under src/Glpi/Console/Task/ is task:unlock.
    systemd.services.glpi-cron = {
      description = "GLPI task scheduler";
      after = [ "mysql.service" ];
      environment = glpiEnv;
      serviceConfig = {
        Type = "oneshot";
        User = "glpi";
        Group = "glpi";
        ExecStart = "${php}/bin/php ${cfg.package}/front/cron.php";
      };
    };

    systemd.timers.glpi-cron = {
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = "minutely";
        # A laptop is asleep most of the day; without this, notifications and
        # scheduled tasks simply never fire for those hours.
        Persistent = true;
        RandomizedDelaySec = "15s";
      };
    };

    # Nightly refresh of LDAP users already in GLPI (name, email, phone,
    # groups), services.glpi.ldapSync - on this laptop directory 1, "Company
    # directory" (see openldap.nix and
    # ~/docs/gl-ldap-plan.md). --only-update-existing: new users still arrive
    # by logging in or by an import, never by this job.
    # --no-interaction: without it the command stops at a confirmation
    # prompt. What happens to users deleted from LDAP is GLPI's own setting
    # (Setup > Authentication, user_deleted_ldap_*), all "keep" on 2026-12-08.
    systemd.services.glpi-ldap-sync = lib.mkIf cfg.ldapSync.enable {
      description = "GLPI: synchronize LDAP users";
      after = [ "mysql.service" "openldap.service" ];
      wants = [ "openldap.service" ];
      environment = glpiEnv;
      serviceConfig = {
        Type = "oneshot";
        User = "glpi";
        Group = "glpi";
        ExecStart = "${glpi-console}/bin/glpi-console ldap:synchronize_users --ldap-server-id=${toString cfg.ldapSync.serverId} --only-update-existing --no-interaction";
      };
    };

    systemd.timers.glpi-ldap-sync = lib.mkIf cfg.ldapSync.enable {
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = cfg.ldapSync.schedule;
        # runs at the next wake-up if the laptop slept through 03:00
        Persistent = true;
        RandomizedDelaySec = "10m";
      };
    };

    environment.systemPackages = [ glpi-console ];
  };
}
