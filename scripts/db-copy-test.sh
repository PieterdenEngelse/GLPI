#!/usr/bin/env bash
# Copy the main MariaDB into the TEST MariaDB, replacing everything in it.
#
#   scripts/db-copy-test.sh             # copy
#   DRY_RUN=1 scripts/db-copy-test.sh   # say what would be replaced; change nothing
#
# The glpi-inv backend runs this for the "copy db to testdb" button on the
# Maria tab, as its own user. No root: the account it runs as logs in over the
# socket on both servers and holds what a dump and a load need.
#
# THE MAIN SERVER IS ONLY READ - one mariadb-dump with --single-transaction,
# which reads InnoDB inside one snapshot without blocking GLPI and takes no
# global lock. Everything this writes, it writes to the test server.
#
# Exit codes, the same scheme as db-restart.sh so the page reads both alike:
#   0  done (or, with DRY_RUN, the preview)
#   2  refused before anything changed - a safety check said no
#   3  not possible here - a server is not running, or a tool is missing
#   4  failed partway through the load: the test copy may be incomplete.
#      Unlike db-restart.sh there is nothing to put back - the old test data
#      was already dropped - so the cure is to run the copy again.
#
# MAIN_SOCKET and TEST_SOCKET override the two sockets, for testing this
# against throwaway servers. The safety checks still apply to whatever they
# point at.
set -uo pipefail

MAIN=${MAIN_SOCKET:-/run/mysqld/mysqld.sock}
TEST=${TEST_SOCKET:-/run/mysqld-test/mysqld.sock}
main() { mariadb --socket="$MAIN" "$@"; }
test_db() { mariadb --socket="$TEST" "$@"; }

for tool in mariadb mariadb-dump; do
  command -v "$tool" >/dev/null || { echo "$tool is not on PATH" >&2; exit 3; }
done
[ -S "$MAIN" ] || { echo "the main server is not running: no socket at $MAIN" >&2; exit 3; }
[ -S "$TEST" ] || {
  echo "the test server is not running: no socket at $TEST" >&2
  echo "it is mysql-test.service, defined in /etc/nixos/mariadb-test.nix" >&2
  exit 3
}

# --- safety checks: every one runs before anything is dropped -------------

# 1. The target must be the test server and not the main one. Everything
#    below DROPS databases on whatever $TEST is, so a wrong path has to fail
#    here. Port AND datadir: the port is the convention, the datadir is the
#    fact - two sockets onto one server share a datadir whatever they claim.
read -r main_port main_dir < <(main -N -B -e 'SELECT @@port, @@datadir') \
  || { echo "could not query the main server at $MAIN" >&2; exit 3; }
read -r test_port test_dir < <(test_db -N -B -e 'SELECT @@port, @@datadir') \
  || { echo "could not query the test server at $TEST" >&2; exit 3; }
if [ "$main_dir" = "$test_dir" ]; then
  echo "refusing: both sockets reach the same server ($main_dir)" >&2
  exit 2
fi
if [ "$test_port" != "3307" ] || [ "$main_port" != "3306" ]; then
  echo "refusing: expected main on 3306 and test on 3307, found main=$main_port test=$test_port" >&2
  exit 2
fi

# 2. The account doing the load must exist in MAIN's accounts. The load
#    replaces the test server's accounts with main's and FLUSHes them partway
#    through the file; every view after that point is created by an account
#    that must still exist, or it fails with ERROR 1449 ("the user specified
#    as a definer does not exist"). Measured 2026-11-30 against throwaway
#    servers - both the failure and the passing case.
loader=$(test_db -N -B -e 'SELECT CURRENT_USER()')
l_user=${loader%@*}
l_host=${loader#*@}
if [ "$(main -N -B -e "SELECT COUNT(*) FROM mysql.global_priv
        WHERE User='$l_user' AND Host='$l_host'")" != "1" ]; then
  echo "refusing: this runs as $loader, which does not exist on the main server," >&2
  echo "so the load would lose its own account partway through (ERROR 1449)." >&2
  exit 2
fi

# --------------------------------------------------------------------------

# System schemas are each server's own and are never dropped.
SYSTEM="'mysql','sys','information_schema','performance_schema'"
list_dbs() {
  "$@" -N -B -e "SELECT schema_name FROM information_schema.schemata
                  WHERE schema_name NOT IN ($SYSTEM) ORDER BY 1"
}

echo "main  $main_port  $(list_dbs main | tr '\n' ' ')"
echo "test  $test_port  $(list_dbs test_db | tr '\n' ' ')"
echo "running as $loader"
echo

if [ -n "${DRY_RUN:-}" ]; then
  echo "Nothing changed. Copying replaces every database on the test server"
  echo "with a fresh copy of the main one; any change made there is lost."
  echo "The main server is only read."
  exit 0
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/db-copy-test.XXXXXX")
chmod 700 "$tmp"
trap 'rm -rf -- "$tmp"' EXIT

# Dumped to a file before anything on the test server is touched: a dump
# that fails leaves the test copy exactly as it was.
echo "1/4 dumping main (read-only)"
if ! mariadb-dump --socket="$MAIN" \
    --all-databases --single-transaction \
    --routines --events --triggers --flush-privileges \
    > "$tmp/main.sql" 2> "$tmp/dump.err"; then
  cat "$tmp/dump.err" >&2
  echo "the dump failed; the test copy was not touched" >&2
  exit 3
fi
echo "    $(du -h "$tmp/main.sql" | cut -f1) dumped"

echo "2/4 dropping the test copy's databases"
for db in $(list_dbs test_db); do
  test_db -e "DROP DATABASE \`$db\`" || { echo "could not drop $db" >&2; exit 4; }
done

echo "3/4 loading into test"
test_db < "$tmp/main.sql" || { echo "the load failed partway; run the copy again" >&2; exit 4; }
test_db -e "FLUSH PRIVILEGES" || exit 4

echo "4/4 comparing table counts per database"
count_tables() {
  "$@" -N -B -e "SELECT table_schema, COUNT(*) FROM information_schema.tables
                  WHERE table_schema NOT IN ($SYSTEM) GROUP BY 1 ORDER BY 1"
}
if diff <(count_tables main) <(count_tables test_db) > "$tmp/diff"; then
  count_tables test_db | sed 's/^/    /'
  echo
  echo "Done: the test copy matches main."
  exit 0
fi
echo "MISMATCH between main and test (< main, > test):" >&2
cat "$tmp/diff" >&2
exit 4
