#!/usr/bin/env bash
# Smoke test of the Windows artefacts under Wine (installer plan, phase 7).
#
#   just test-windows
#
# Wine is NOT Windows: no real service accounts, no real ACLs, its own
# icacls/sc/net. What this catches is everything short of that - the .exe
# runs and serves, the MSI installs, registers the service, runs its custom
# action, upgrades and uninstalls, and the zip's install-service works. The
# real check is docs/windows-checklist.md on Windows itself.
#
# Run through `just test-windows`, which builds the current MSI, an upgrade
# MSI (current patch + 1), and picks the newest kept release as the first
# install.
# Binds 127.0.0.1:3292 - not 3200, this laptop's own glpi-inv.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
out=$repo/dist/out
v=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repo/Cargo.toml" | head -1)
# The upgrade MSI: the current build with a higher ProductVersion (`just
# test-windows` builds it as current patch + 1).
up=${GLPI_INV_UPGRADE_VERSION:?set by just test-windows}
# First install: the previous release's MSI (installer plan 2.7e) if one is
# kept in dist/releases, else the current build.
first_msi=$out/glpi-inv-$v-x64.msi first_label=$v
if [ -n "${GLPI_INV_PREV:-}" ]; then
    pv=$(awk '/^version /{print $2}' "$GLPI_INV_PREV/RELEASE")
    first_msi=$GLPI_INV_PREV/glpi-inv-$pv-x64.msi
    first_label="$pv ($(awk '/^rev /{print substr($2,1,7)}' "$GLPI_INV_PREV/RELEASE"), the previous release)"
fi
bind=127.0.0.1:3292
stub_port=18081

export WINEPREFIX=$HOME/.cache/glpi-inv-wine WINEDEBUG=-all WINEARCH=win64
pf="$WINEPREFIX/drive_c/Program Files/glpi-inv"
pd="$WINEPREFIX/drive_c/ProgramData/glpi-inv"

pass() { printf '  \033[32mPASS\033[0m %s\n' "$*"; }
fail() { printf '  \033[31mFAIL\033[0m %s\n' "$*"; exit 1; }
check() { local what=$1; shift; if "$@" >/dev/null 2>&1; then pass "$what"; else fail "$what"; fi; }
serving() {
    curl -sf --retry 20 --retry-connrefused --retry-delay 1 "http://$bind/api/health" >/dev/null &&
        curl -sf "http://$bind/" | grep -q '\.js'
}
not_serving() { ! curl -sf --max-time 2 "http://$bind/api/health" >/dev/null; }
regq() { wine reg query 'HKLM\System\CurrentControlSet\Services\glpi-inv' 2>/dev/null | tr -d '\r'; }

cleanup() {
    local rc=$?
    wineserver -k 2>/dev/null || true
    [ -n "${stub_pid:-}" ] && kill "$stub_pid" 2>/dev/null || true
    exit "$rc"
}
trap cleanup EXIT

[ -e "$out/glpi-inv-$v-x64.msi" ] && [ -e "$out/glpi-inv-$up-x64.msi" ] ||
    { echo "build both MSIs on Windows first (scripts\build-msi.ps1, and -Version $up) and copy them into $out" >&2; exit 1; }
not_serving || { echo "something already answers on $bind" >&2; exit 1; }

rm -rf "$WINEPREFIX"
# Persistent: by default wineserver exits a few seconds after the last
# ordinary process (here `net start`), taking the service host with it -
# the service then "dies" after ~3 s with nothing in its log.
mkdir -p "$WINEPREFIX"
wineserver -p
wineboot --init >/dev/null 2>&1
python3 "$repo/nix/stub-glpi.py" "$stub_port" &
stub_pid=$!

configure() { # write credentials the way an admin would, CRLF
    sed -i -e 's/^GLPI_CLIENT_ID=\r$/GLPI_CLIENT_ID=test-client\r/' \
        -e 's/^GLPI_CLIENT_SECRET=\r$/GLPI_CLIENT_SECRET=test-secret\r/' \
        -e 's/^GLPI_USERNAME=\r$/GLPI_USERNAME=inv\r/' \
        -e 's/^GLPI_PASSWORD=\r$/GLPI_PASSWORD=test-password\r/' "$1"
    printf 'GLPI_URL=http://127.0.0.1:%s\r\nGLPI_INV_BIND=%s\r\n' "$stub_port" "$bind" >>"$1"
}

echo "== the .exe"
check "--version" sh -c "wine '$repo/dist/stage/windows/glpi-inv.exe' --version | grep -q 'glpi-inv-backend $v'"
check "run-service from a console says what it is for" \
    sh -c "wine '$repo/dist/stage/windows/glpi-inv.exe' run-service 2>&1 | grep -q 'Service Control Manager'"

echo "== MSI $first_label"
wine msiexec /i "$first_msi" /qn ADDLOCAL=Main /l*v "$WINEPREFIX/install.log" || { tail -30 "$WINEPREFIX/install.log" | tr -d '\r'; fail "msiexec /i"; }
pass "msiexec /i, quiet"
check "exe in Program Files" test -f "$pf/glpi-inv.exe"
check "env created from the template by secure-config" sh -c "grep -q 'print-env-template' '$pd/env' && grep -q \$'\r' '$pd/env'"
# Wine resolves ProgramMenuFolder to the per-user menu even with
# ALLUSERS=1 (the MSI has it; install.log shows Wine's choice). Windows puts
# it in the all-users menu - docs/windows-checklist.md checks that.
check "Start-menu link (all-users, or per-user under Wine)" sh -c "ls '$WINEPREFIX'/drive_c/ProgramData/Microsoft/Windows/'Start Menu'/Programs/glpi-inv/*.url '$WINEPREFIX'/drive_c/users/*/AppData/Roaming/Microsoft/Windows/'Start Menu'/Programs/glpi-inv/*.url 2>/dev/null | grep -q dashboard"
check "secure-config ran (logs dir made by it)" test -d "$pd/logs"
check "service registered: run-service, LocalService, manual" \
    sh -c "r=\$(wine reg query 'HKLM\\System\\CurrentControlSet\\Services\\glpi-inv' 2>/dev/null | tr -d '\r'); echo \"\$r\" | grep -q 'run-service' && echo \"\$r\" | grep -qi 'LocalService' && echo \"\$r\" | grep -q 'Start.*0x3'"
check "not started by the install" not_serving

# Wine's msi writes the service's registry key, but the services.exe this
# persistent session started earlier never learns of it ("Could not get
# handle to service"); a new session reads the registry afresh. Windows
# Installer registers through the service manager itself - no such step.
wine_session_restart() { wineserver -k; wineserver -w 2>/dev/null || true; wineserver -p; }
wine_session_restart

configure "$pd/env"
wine net start glpi-inv >>"$WINEPREFIX/net.log" 2>&1 || true
check "net start: the service serves the page" serving
check "the service writes its log file" sh -c "ls '$pd/logs' | grep -q '^glpi-inv.log'"
wine net stop glpi-inv >/dev/null 2>&1 || true
check "net stop: it stops" sh -c "for i in \$(seq 10); do curl -sf --max-time 1 http://$bind/api/health >/dev/null || exit 0; sleep 1; done; exit 1"
check "it logged a clean stop" sh -c "cat '$pd'/logs/glpi-inv.log* | grep -q 'stopped'"
sum1=$(sha256sum "$pd/env")

echo "== MSI $up, the current build (major upgrade)"
wine msiexec /i "$out/glpi-inv-$up-x64.msi" /qn ADDLOCAL=Main /l*v "$WINEPREFIX/upgrade.log" || { tail -30 "$WINEPREFIX/upgrade.log" | tr -d '\r'; fail "msiexec upgrade"; }
pass "msiexec /i of the newer version"
wine_session_restart
check "upgrade keeps the env file byte-identical" test "$(sha256sum "$pd/env")" = "$sum1"
check "upgrade installed the current exe" cmp -s "$pf/glpi-inv.exe" "$repo/dist/stage/windows/glpi-inv.exe"
check "one product registered, not two" sh -c "[ \$(wine reg query 'HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall' /s 2>/dev/null | tr -d '\r' | grep -c 'DisplayName.*glpi-inv') = 1 ]"
check "service still registered" sh -c "wine reg query 'HKLM\\System\\CurrentControlSet\\Services\\glpi-inv' >/dev/null 2>&1"
wine net start glpi-inv >>"$WINEPREFIX/net.log" 2>&1 || true
check "starts and serves after the upgrade" serving
wine net stop glpi-inv >/dev/null 2>&1 || true

echo "== uninstall"
wine msiexec /x "$out/glpi-inv-$up-x64.msi" /qn >/dev/null 2>&1 || fail "msiexec /x"
check "exe removed" test ! -e "$pf/glpi-inv.exe"
check "service removed" sh -c "! wine reg query 'HKLM\\System\\CurrentControlSet\\Services\\glpi-inv' >/dev/null 2>&1"
check "env file kept (never the MSI's)" test "$(sha256sum "$pd/env")" = "$sum1"

echo "== zip + install-service"
z=$WINEPREFIX/drive_c/glpi-inv-zip; mkdir -p "$z"
(cd "$z" && unzip -qo "$out/glpi-inv-$v-windows-x64.zip")
check "install-service" wine "$z/glpi-inv.exe" install-service
check "registered with the zip's exe" sh -c "wine reg query 'HKLM\\System\\CurrentControlSet\\Services\\glpi-inv' 2>/dev/null | tr -d '\r' | grep -qi 'glpi-inv-zip'"
check "uninstall-service" wine "$z/glpi-inv.exe" uninstall-service
check "gone again" sh -c "! wine reg query 'HKLM\\System\\CurrentControlSet\\Services\\glpi-inv' >/dev/null 2>&1"

echo "all Windows (Wine) tests passed"
