# Copying GLPI's database into the test one

The Maria tab's **Test database** tile ("copy db to testdb") replaces
everything on a second MariaDB - `mysql-test.service`, port 3307, socket
`/run/mysqld-test/mysqld.sock` - with a fresh copy of the main one. That
server is defined outside this repo, in `/etc/nixos/mariadb-test.nix`, and
exists to be changed and broken; this is how it is reset.

`scripts/db-copy-test.sh` does the work and `backend/src/db_copy.rs` only runs
it, like `db-restart.sh` and `db_restart.rs`. The same exit codes: 0 done or
previewed, 2 refused, 3 not possible here, 4 failed partway. Unlike a restart,
4 has nothing to roll back - the test data was already dropped - so the cure
is to run it again.

**It is not a write to a table GLPI manages.** The rule in CLAUDE.md protects
the server GLPI uses; GLPI does not use the test server. The main server is
read once, by `mariadb-dump --single-transaction`, which takes no global lock.

Worth not undoing:

- **The target is checked before anything is dropped**: it must report port
  3307 AND a different `@@datadir` from the main server. The port is the
  convention, the datadir is the fact - two sockets onto one server share a
  datadir whatever port they claim. Pointing `TEST_SOCKET` at the main
  socket is refused with 2; that case is tested by hand, not in CI, because
  it needs a running server.
- **The account doing the load must exist in the MAIN server's accounts.**
  The dump replaces the test server's accounts and FLUSHes them partway
  through; every view after that is created by the loading account, and if
  it is gone the load stops with ERROR 1449 ("the user specified as a
  definer does not exist"). Five `glpi_report` views and glpi_inv's event
  have DEFINER `pde@localhost`. The backend runs as pde, which exists on
  main with socket login, so this holds; the script checks it rather than
  assuming. A dump WITHOUT `--flush-privileges` fails the same way on the
  definer itself - that is how the first attempt at this failed.
- **It dumps to a file first.** A failed dump leaves the test copy untouched.
- **One copy at a time** - a process-wide lock in `db_copy`, 409 on a second
  click. A copy takes 21 s into an empty server and 27 s over a full one
  (measured 2026-11-30).
- **Two clicks.** The first is a DRY_RUN preview, allowed with the flag off;
  the copy is a second button on the preview.

Testing it without touching the real test server: run a throwaway mariadbd
bound to `127.0.0.2:3307` - `skip-networking` reports port 0 and the guard
refuses it - and point `TEST_SOCKET` at its socket. `mariadb-install-db`
run as pde creates a pde account, which happens to be the realistic case
here; drop it to see the 1449 path.

---

Part of the guidance in [CLAUDE.md](../../CLAUDE.md).
