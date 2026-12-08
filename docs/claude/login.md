# This app's own login (LDAP), added 2026-12-08

Off unless `GLPI_INV_LDAP_URL` is set. With it, every `/api` path except
`/api/health`, `/api/login`, `/api/logout` and `/api/me` answers 401 until the
browser holds a session cookie. The design and its limits are in the header
of `backend/src/auth.rs`; read that before changing anything here.

| env | meaning | default |
|---|---|---|
| `GLPI_INV_LDAP_URL` | the directory, e.g. `ldap://127.0.0.1:389` | unset = no login |
| `GLPI_INV_LDAP_USER_DN` | DN to bind as, `{}` = the typed name | `uid={},ou=people,dc=example,dc=local` |
| `GLPI_INV_LDAP_GROUP` | only members of this group may sign in | unset = any directory user |

- A bind as the user, then `memberOf` read from their own entry. No service
  account: the directory's `svc-glpi` is GLPI's (see `~/docs/gl-ldap-plan.md`).
- Empty passwords are refused before LDAP (an empty simple bind is an
  unauthenticated bind and may succeed). Names are limited to `[A-Za-z0-9._-]`.
- A failed login waits 2 s. There is no lockout anywhere else in the chain.
- Sessions are in memory, 8 hours, not sliding. A restart signs everyone out.
- The cookie is not `Secure`: plain HTTP on loopback. Add TLS before binding
  wider than 127.0.0.1.
- Frontend: `App` asks `/api/me` once a minute and shows `LoginScreen`
  instead of the router while it answers 401. A failed check (backend down) is
  not treated as signed out. Sign-out sits at the foot of the sidebar.

This login is separate from the GLPI account the backend itself uses
(`GLPI_USERNAME`, `inv`), which since 2026-12-08 also authenticates through
the same directory, via GLPI.
