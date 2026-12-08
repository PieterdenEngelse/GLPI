# A writable TEST copy of this machine's MariaDB, on the same machine.
#
# WHAT IT IS. A second mariadbd - its own data directory, socket and port -
# holding a copy of the main server's databases that you are free to change,
# break and throw away. It does NOT stay in sync on its own: you refresh it
# from the main server when you choose, with mariadb-test-refresh.sh.
#
#   main  /run/mysqld/mysqld.sock       127.0.0.1:3306 (+ ::1)   GLPI uses this
#   test  /run/mysqld-test/mysqld.sock  127.0.0.1:3307           yours to break
#
# Connect with:  mariadb -S /run/mysqld-test/mysqld.sock
#
# WHY NOT A LIVE REPLICA. That was the first design, and it is the wrong tool
# for testing in both directions. Replication only flows main -> copy, so it
# would quietly undo test changes; and a test change it then trips over (a row
# deleted on the copy that the main server later updates) stops replication
# outright. A copy that is written to cannot also be a mirror. Refresh-on-
# demand gives a writable copy with a known, recent starting point instead.
#
# THE MAIN SERVER IS NOT CHANGED by this file - no binary log, no restart, no
# new account. The refresh script only ever READS from it (mariadb-dump).
{ config, pkgs, ... }:

let
  pkg = config.services.mysql.package;
  datadir = "/var/lib/mysql-test";
  rundir = "/run/mysqld-test";

  # In the store on purpose: there is no secret in it.
  cnf = pkgs.writeText "mysql-test.cnf" ''
    [mysqld]
    datadir=${datadir}
    socket=${rundir}/mysqld.sock
    pid-file=${rundir}/mysqld.pid

    # Loopback only. Reachable by tools on this machine and nothing else.
    # The refresh script checks this port before it wipes anything, so it can
    # never mistake the main server (3306) for this one.
    port=3307
    bind-address=127.0.0.1

    # OFF by default, deliberately. The copy carries glpi_inv's EVENT (the
    # history sampler), and with the scheduler on it would start sampling on
    # its own, writing rows into the test glpi_inv every minute. Harmless,
    # but it means the test database changes under you while you are not
    # touching it - exactly what a test should not do. If a test needs events
    # running: SET GLOBAL event_scheduler = ON;  (until the next restart).
    event_scheduler=OFF

    # Deliberately NOT the main server's init-file: that replays the tuning
    # for the server GLPI uses and means nothing here.

    # This box has 7.6 GB and an OOM habit (box-oom-prone-7gb). The whole
    # dataset is ~140 MB, so a small pool holds it, and the test server
    # cannot crowd out the main one.
    innodb_buffer_pool_size=64M
    performance_schema=OFF
  '';

  # A fresh data directory needs the system tables before mariadbd starts.
  # Socket auth for root, same as the main server: no password anywhere.
  initDatadir = pkgs.writeShellScript "mysql-test-init" ''
    if [ ! -d ${datadir}/mysql ]; then
      ${pkg}/bin/mariadb-install-db \
        --defaults-file=${cnf} \
        --basedir=${pkg} \
        --auth-root-authentication-method=socket \
        --skip-test-db
    fi
  '';
in
{
  systemd.services.mysql-test = {
    description = "MariaDB writable test copy (port 3307), refreshed on demand";
    after = [ "network.target" ];
    wantedBy = [ "multi-user.target" ];

    serviceConfig = {
      Type = "notify";
      User = config.services.mysql.user;
      Group = config.services.mysql.group;

      StateDirectory = "mysql-test";
      StateDirectoryMode = "0700";
      RuntimeDirectory = "mysqld-test";
      RuntimeDirectoryMode = "0755";

      ExecStartPre = initDatadir;
      ExecStart = "${pkg}/bin/mariadbd --defaults-file=${cnf}";

      Restart = "on-failure";
      TimeoutStartSec = 600;

      # Hard ceiling, for the same OOM reason as the small buffer pool: if a
      # test runs away, it is the test server that gets killed, not the box.
      MemoryMax = "512M";
    };
  };
}
