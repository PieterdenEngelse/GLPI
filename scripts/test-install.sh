#!/usr/bin/env bash
# Install tests for the Linux packages and the tarball (installer plan 5).
#
#   just test-install [debian|ubuntu|fedora|opensuse|arch|all]
#
# Needs `just dist-linux` and `just dist-linux 2` first (release 1 and 2 of
# the same version, so the upgrade is real). Per distro, in a fresh container
# with systemd as PID 1:
#   package:  install -> stays stopped, user + perms -> configure ->
#             check-config passes -> starts and serves -> upgrade to release 2
#             keeps the env file byte-identical and restarts -> remove keeps
#             the config -> (deb) purge removes it
#   tarball:  install.sh --system -> serves -> rerun keeps the env file ->
#             --uninstall removes exactly what it put; --user places and
#             removes its files
#   arch:     the PKGBUILD builds with makepkg and installs the same files
#
# Rootless podman with --network=host: the stub GLPI runs on the host
# (127.0.0.1:18080) and the service under test binds 127.0.0.1:3291 - NOT
# 3200, which is this laptop's own glpi-inv. Nothing system-wide is
# configured: policy and registries come from dist/test/, storage lives in
# ~/.cache/glpi-inv-containers (podman system reset --force clears it).
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
out=$repo/dist/out
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$repo/Cargo.toml" | head -1)

# The previous release (installer plan 2.7e): a dist/releases/<v>-<rev>
# directory from `just dist`. Set, every first install comes from it and the
# upgrade goes to the current build - real older code upgraded to newer.
# Unset (before the first release), the current build is installed as
# release 1 and upgraded to its own release 2.
# What the upgrade must leave installed: the current build's own --version.
current_version=$("$repo/dist/stage/linux/glpi-inv" --version)
prev=${GLPI_INV_PREV:-}
if [ -n "$prev" ]; then
    prev=$(cd "$prev" && pwd)
    prev_version=$(awk '/^version /{print $2}' "$prev/RELEASE")
    prev_rev=$(awk '/^rev /{print substr($2,1,7)}' "$prev/RELEASE")
    echo "upgrade tests: from release $prev_version ($prev_rev) to the current build"
fi
stub_port=18080
bind=127.0.0.1:3291

cfg=$repo/dist/test
export CONTAINERS_REGISTRIES_CONF=$cfg/registries.conf
storage_conf=$(mktemp)
cat >"$storage_conf" <<EOF
[storage]
driver = "overlay"
graphroot = "$HOME/.cache/glpi-inv-containers/storage"
runroot = "${XDG_RUNTIME_DIR:-/tmp}/glpi-inv-containers"
EOF
export CONTAINERS_STORAGE_CONF=$storage_conf
pm() { podman "$@"; }
policy=(--signature-policy "$cfg/policy.json")

# distro -> image | format | preparation inside the image
declare -A IMAGE=(
    [debian]=docker.io/library/debian:13
    [ubuntu]=docker.io/library/ubuntu:26.04
    [fedora]=docker.io/library/fedora:45
    [opensuse]=docker.io/opensuse/leap:16.0
    [arch]=docker.io/library/archlinux:latest
)
declare -A FORMAT=([debian]=deb [ubuntu]=deb [fedora]=rpm [opensuse]=rpm [arch]=arch)
declare -A PREP=(
    [debian]="export DEBIAN_FRONTEND=noninteractive && apt-get update && apt-get install -y --no-install-recommends systemd systemd-sysv && apt-get clean"
    [ubuntu]="export DEBIAN_FRONTEND=noninteractive && apt-get update && apt-get install -y --no-install-recommends systemd systemd-sysv && apt-get clean"
    [fedora]="dnf install -y systemd util-linux && dnf clean all"
    [opensuse]="zypper -n install systemd && zypper clean -a"
    [arch]="pacman -Sy --noconfirm --needed fakeroot && pacman -Scc --noconfirm"
)

pass() { printf '  \033[32mPASS\033[0m %s\n' "$*"; }
fail() { printf '  \033[31mFAIL\033[0m %s\n' "$*"; exit 1; }
check() { local what=$1; shift; if "$@" >/dev/null 2>&1; then pass "$what"; else fail "$what"; fi; }

c=""   # current container
x() { pm exec "$c" sh -c "$1"; }
# Keeps the exit status: a cleanup that returned 0 once made a failed run
# report success.
cleanup() {
    local rc=$?
    [ -n "$c" ] && pm rm -f "$c" >/dev/null 2>&1 || true
    [ -n "${stub_pid:-}" ] && kill "$stub_pid" 2>/dev/null || true
    rm -f "$storage_conf"
    exit "$rc"
}
trap cleanup EXIT

image_for() {
    local d=$1 tag=localhost/glpi-inv-test-$1
    if ! pm image exists "$tag"; then
        echo "  building $tag from ${IMAGE[$d]} (first run only)" >&2
        printf 'FROM %s\nRUN %s\n' "${IMAGE[$d]}" "${PREP[$d]}" |
            pm build "${policy[@]}" -q -t "$tag" -f - "$cfg" >/dev/null
    fi
    echo "$tag"
}

boot() {
    local d=$1
    [ -n "$c" ] && pm rm -f "$c" >/dev/null 2>&1 || true
    c=glpi-inv-test-$d
    pm rm -f "$c" >/dev/null 2>&1 || true
    # --privileged: the unit's sandboxing (ProtectSystem=strict and the rest)
    # needs mount namespaces, and without it systemd fails the start with
    # 217/USER "Failed to keep CAP_SYS_ADMIN". Rootless, so "privileged" is
    # still confined to this user's namespace. The unit is tested as shipped.
    pm run -d --name "$c" --privileged --systemd=always --network=host \
        -v "$out:/pkgs:ro" ${prev:+-v "$prev:/prev:ro"} "$(image_for "$d")" /usr/lib/systemd/systemd >/dev/null
    for _ in $(seq 60); do
        s=$(x 'systemctl is-system-running 2>/dev/null' || true)
        case "$s" in running | degraded) return 0 ;; esac
        sleep 1
    done
    fail "systemd did not come up in $c (state: $s)"
}

configure_env() {
    x "sed -i -e 's/^GLPI_CLIENT_ID=\$/GLPI_CLIENT_ID=test-client/' \
              -e 's/^GLPI_CLIENT_SECRET=\$/GLPI_CLIENT_SECRET=test-secret/' \
              -e 's/^GLPI_USERNAME=\$/GLPI_USERNAME=inv/' \
              -e 's/^GLPI_PASSWORD=\$/GLPI_PASSWORD=test-password/' $1 &&
       printf 'GLPI_URL=http://127.0.0.1:$stub_port\nGLPI_INV_BIND=$bind\n' >> $1"
}

serving() {
    curl -sf --retry 20 --retry-connrefused --retry-delay 1 "http://$bind/api/health" >/dev/null &&
        curl -sf "http://$bind/" | grep -q '\.js'
}
not_serving() { ! curl -sf --max-time 2 "http://$bind/api/health" >/dev/null; }

# install_pkg FORMAT first|upgrade - first: the previous release if there
# is one, else the current build as release 1; upgrade: the current build
# as release 2, which is newer than either.
install_pkg() {
    local dir=/pkgs v=$version r=1
    if [ "$2" = upgrade ]; then r=2
    elif [ -n "$prev" ]; then dir=/prev v=$prev_version
    fi
    case $1 in
        deb) x "dpkg -i $dir/glpi-inv_${v}-${r}_amd64.deb" ;;
        # --nosignature: Fedora 45's rpm refuses an unsigned package ("does
        # not verify: no signature"), and these are unsigned until a signing
        # key is decided (plan, phase 6 notes). Every other check still runs.
        rpm) x "rpm -U --nosignature $dir/glpi-inv-${v}-${r}.x86_64.rpm" ;;
        arch) x "pacman -U --noconfirm $dir/glpi-inv-${v}-${r}-x86_64.pkg.tar.zst" ;;
    esac
}
remove_pkg() {
    case $1 in
        deb) x "dpkg -r glpi-inv" ;;
        rpm) x "rpm -e glpi-inv" ;;
        arch) x "pacman -R --noconfirm glpi-inv" ;;
    esac
}

test_package() {
    local d=$1 f=${FORMAT[$1]}
    echo "== $d: $f package${prev:+ (upgrade from $prev_version $prev_rev)}"
    boot "$d"

    [ "$f" = rpm ] && echo "  NOTE installing with --nosignature: the .rpm is unsigned"
    log=$(install_pkg "$f" first 2>&1) || { echo "$log"; fail "install"; }
    grep -q 'NOT started' <<<"$log" && pass "install, says it is not started" || { echo "$log"; fail "install message"; }
    check "service user exists" x 'getent passwd glpi-inv'
    check "env file is 640 root:glpi-inv" x '[ "$(stat -c "%a %U %G" /etc/glpi-inv/env)" = "640 root glpi-inv" ]'
    check "/etc/glpi-inv is 750" x '[ "$(stat -c %a /etc/glpi-inv)" = 750 ]'
    check "service not enabled" x '! systemctl is-enabled -q glpi-inv'
    check "service not running" x '! systemctl is-active -q glpi-inv'

    configure_env /etc/glpi-inv/env
    check "check-config passes as the service user" \
        x 'runuser -u glpi-inv -- glpi-inv check-config --config /etc/glpi-inv/env'
    x 'systemctl enable --now glpi-inv' >/dev/null 2>&1
    check "starts and serves the page" serving
    pid1=$(x 'systemctl show -p MainPID --value glpi-inv')
    sum1=$(x 'sha256sum /etc/glpi-inv/env')

    log=$(install_pkg "$f" upgrade 2>&1) || { echo "$log"; fail "upgrade"; }
    grep -q 'ok    GLPI API v2.3' <<<"$log" && pass "upgrade runs check-config" || { echo "$log"; fail "upgrade check-config"; }
    check "upgrade installed the current binary ($current_version)" \
        x "[ \"\$(glpi-inv --version)\" = '$current_version' ]"
    check "upgrade keeps the env file byte-identical" x "[ \"\$(sha256sum /etc/glpi-inv/env)\" = '$sum1' ]"
    pid2=$(x 'systemctl show -p MainPID --value glpi-inv')
    [ "$pid2" != 0 ] && [ "$pid2" != "$pid1" ] && pass "upgrade restarted the service ($pid1 -> $pid2)" || fail "restart on upgrade ($pid1 -> $pid2)"
    check "still serves after the upgrade" serving

    remove_pkg "$f" >/dev/null 2>&1 || fail "remove"
    check "remove stops it" not_serving
    check "remove deletes the binary and unit" x '! [ -e /usr/bin/glpi-inv ] && ! [ -e /usr/lib/systemd/system/glpi-inv.service ]'
    check "remove keeps the admin's settings" x 'ls /etc/glpi-inv/env /etc/glpi-inv/env.rpmsave /etc/glpi-inv/env.pacsave 2>/dev/null | grep -q .'
    if [ "$f" = deb ]; then
        x 'dpkg -P glpi-inv' >/dev/null 2>&1
        check "purge removes /etc/glpi-inv" x '! [ -e /etc/glpi-inv ]'
    fi
}

test_tarball() {
    local d=$1 t=glpi-inv-$version-x86_64-linux
    local first=/pkgs/$t.tar.gz ft=$t
    if [ -n "$prev" ]; then ft=glpi-inv-$prev_version-x86_64-linux first=/prev/$ft.tar.gz; fi
    echo "== $d: tarball + install.sh${prev:+ (upgrade from $prev_version $prev_rev)}"
    boot "$d"
    x "mkdir -p /tmp/first /tmp/t && tar -C /tmp/first -xzf $first && tar -C /tmp/t -xzf /pkgs/$t.tar.gz"

    log=$(x "/tmp/first/$ft/install.sh --system" 2>&1) || { echo "$log"; fail "install.sh --system"; }
    check "--system: env 640 root:glpi-inv" x '[ "$(stat -c "%a %U %G" /etc/glpi-inv/env)" = "640 root glpi-inv" ]'
    configure_env /etc/glpi-inv/env
    x 'systemctl enable --now glpi-inv' >/dev/null 2>&1
    check "--system: starts and serves" serving
    sum1=$(x 'sha256sum /etc/glpi-inv/env')
    log=$(x "/tmp/t/$t/install.sh --system" 2>&1) || { echo "$log"; fail "install.sh upgrade"; }
    check "--system upgrade (current install.sh) keeps the env file" x "[ \"\$(sha256sum /etc/glpi-inv/env)\" = '$sum1' ]"
    check "--system upgrade still serves" serving
    # sha256sum, not cmp: Arch's base image has no diffutils.
    check "--system upgrade replaced the binary" \
        x "[ \"\$(sha256sum < /usr/bin/glpi-inv)\" = \"\$(sha256sum < /tmp/t/$t/glpi-inv)\" ]"
    x "/tmp/t/$t/install.sh --system --uninstall" >/dev/null 2>&1 || fail "--uninstall"
    check "--uninstall removes what it put, keeps env" \
        x '! [ -e /usr/bin/glpi-inv ] && ! [ -e /usr/lib/systemd/system/glpi-inv.service ] && ! [ -e /var/lib/glpi-inv/install-manifest ] && [ -e /etc/glpi-inv/env ]'

    x 'useradd -m tester' >/dev/null 2>&1
    x "cp -r /tmp/t /home/tester/t && chown -R tester /home/tester/t"
    x "runuser -u tester -- /home/tester/t/$t/install.sh --user" >/dev/null 2>&1 || fail "install.sh --user"
    check "--user: binary, unit and 640 env in the home" \
        x '[ -x /home/tester/.local/lib/glpi-inv/glpi-inv ] && [ -e /home/tester/.config/systemd/user/glpi-inv.service ] && [ "$(stat -c %a /home/tester/.config/glpi-inv/env)" = 640 ]'
    x "runuser -u tester -- /home/tester/t/$t/install.sh --user --uninstall" >/dev/null 2>&1 || fail "--user --uninstall"
    check "--user --uninstall removes them, keeps env" \
        x '! [ -e /home/tester/.local/lib/glpi-inv/glpi-inv ] && [ -e /home/tester/.config/glpi-inv/env ]'
}

test_pkgbuild() {
    echo "== arch: PKGBUILD"
    boot arch
    x 'useradd -m builder && mkdir /home/builder/b && cp /pkgs/PKGBUILD /pkgs/glpi-inv.install /pkgs/glpi-inv-*-x86_64-linux.tar.gz /home/builder/b/ && chown -R builder /home/builder/b'
    log=$(x 'cd /home/builder/b && runuser -u builder -- makepkg --nodeps 2>&1') || { echo "$log"; fail "makepkg"; }
    pass "makepkg builds it (checksum verified)"
    a=$(x 'pacman -Qlpq /home/builder/b/glpi-inv-*.pkg.tar.zst | grep -v /$ | sort')
    b=$(x "pacman -Qlpq /pkgs/glpi-inv-${version}-1-x86_64.pkg.tar.zst | grep -v /\$ | sort")
    [ "$a" = "$b" ] && pass "same files as the nfpm Arch package" || { diff <(echo "$a") <(echo "$b"); fail "file lists differ"; }
    log=$(x 'pacman -U --noconfirm /home/builder/b/glpi-inv-*.pkg.tar.zst' 2>&1) || { echo "$log"; fail "install"; }
    check "installs, user and perms set" x 'getent passwd glpi-inv && [ "$(stat -c "%a %G" /etc/glpi-inv/env)" = "640 glpi-inv" ]'
}

# ---------------------------------------------------------------------------
[ -e "$out/glpi-inv_${version}-1_amd64.deb" ] && [ -e "$out/glpi-inv_${version}-2_amd64.deb" ] ||
    { echo "run \`just dist-linux\` and \`just dist-linux 2\` first" >&2; exit 1; }
if curl -sf --max-time 1 "http://$bind/api/health" >/dev/null 2>&1; then
    echo "something already answers on $bind - stop it first" >&2; exit 1
fi
python3 "$repo/nix/stub-glpi.py" "$stub_port" &
stub_pid=$!

which=${1:-all}
[ "$which" = all ] && which="debian ubuntu fedora opensuse arch"
for d in $which; do
    [ -n "${IMAGE[$d]:-}" ] || { echo "unknown distro: $d" >&2; exit 2; }
    test_package "$d"
    test_tarball "$d"
    [ "$d" = arch ] && test_pkgbuild
done
echo "all install tests passed: $which"
