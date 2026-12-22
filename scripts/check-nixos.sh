#!/usr/bin/env bash
# Test this repo's GLPI server module against the machine before copying it
# into /etc/nixos. Nothing here needs root and nothing touches the system.
#
# WHY. /etc/nixos is what this machine is built from; the repo is the
# published module. Copying the repo's glpi.nix over the live one puts
# whatever was last committed onto the running machine at the next rebuild,
# tried or not. This makes the copy a decision made after seeing its effect:
#
#   1. copies /etc/nixos to a temp dir twice - "live" and "candidate"
#   2. puts the repo's glpi.nix, local-ca.nix, glpi-icon-*.{js,css} and glpi-plugins/ into
#      the candidate, exactly as a copy would
#   3. evaluates both and compares what the module decides: the GLPI package,
#      MariaDB's settings, the GLPI tmpfiles rules, the nginx virtual hosts
#   4. builds the candidate's whole system, which is what nixos-rebuild would
#      do - a module that evaluates can still fail to build
#   5. names every file the copy adds that /etc/nixos's git does not track,
#      because a flake cannot see an untracked file and the rebuild would fail
#      on it (this is what broke the first icon rebuild, 2026-11-30)
#
# Evaluated with path:, not as the git repo /etc/nixos is - so step 5 is how
# the untracked-file trap is caught, not the evaluation.
#
# Exit 0: the candidate builds; read the differences. Non-zero: it does not,
# and nothing should be copied.
#
# --install (`just install-nixos`) goes on to do the copy, so testing is not
# a separate step anyone has to remember: the build above has to succeed, the
# differences are shown, and only an explicit "y" copies, git-adds and runs
# nixos-rebuild switch. Anything but "y" - or no terminal to ask on - copies
# nothing.
#
# --if-changed also catches the dashboard's own tuning files (php-tuning.nix,
# nginx-tuning.nix): when one was written after the running system was
# built, the dashboard has saved settings nothing has applied yet. With
# --install it then offers the rebuild that applies them, behind the same "y".
set -euo pipefail

install=false
if_changed=false
for arg in "$@"; do
    case "$arg" in
        --install) install=true ;;
        --if-changed) if_changed=true ;;
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

repo="$(cd "$(dirname "$0")/.." && pwd)"
live_dir="${NIXOS_DIR:-/etc/nixos}"
host="${NIXOS_HOST:-nixos}"
files=(glpi.nix local-ca.nix glpi-icon-relations.js glpi-icon-aliases.css glpi-plugins)

# The dashboard's tuning files, as its own env file names them - the same
# paths the backend writes. Only the two path variables are read, not the
# whole file: it also holds credentials.
env_file="${GLPI_INV_ENV:-$HOME/.config/glpi-inv/env}"
tuning_files=()
for var in GLPI_INV_PHP_TUNING GLPI_INV_NGINX_TUNING; do
    path="$(grep -E "^$var=" "$env_file" 2>/dev/null | tail -1 | cut -d= -f2- | tr -d '"' || true)"
    if [[ -n "$path" && -f "$path" ]]; then tuning_files+=("$path"); fi
done

# Tuning files written since the running system was built, and - with
# --install and a terminal - the rebuild that applies them.
#
# "Since it was built" is /run/current-system's own timestamp: every switch
# re-points that link, so its lstat mtime is when the running system was
# activated. A file newer than that holds something no rebuild has applied.
# (A save that was later undone still counts; the question costs an "n".)
tuning_pending() {
    local built f answer
    local pending=()
    built="$(stat -c %Y /run/current-system)"
    for f in "${tuning_files[@]}"; do
        if (( $(stat -c %Y "$f") > built )); then pending+=("$f"); fi
    done
    ((${#pending[@]})) || return 0

    echo
    echo "Dashboard settings saved since the running system was built ($(date -d @"$built" '+%F %T')):"
    for f in "${pending[@]}"; do
        echo "  $f (changed $(date -r "$f" '+%F %T'))"
        # The setting lines only, so the question is about something visible.
        grep -E '^\s+[a-z]' "$f" | grep -v 'phpOptions = ' | sed 's/^ */      /' || true
        if ! git -C "$live_dir" ls-files --error-unmatch "$f" >/dev/null 2>&1; then
            echo "      NOT TRACKED in $live_dir's git - the rebuild cannot see it until added:"
            echo "      sudo git -C $live_dir add $f"
        fi
    done
    if ! $install; then
        echo "Not applied. A nixos-rebuild switch applies them."
        return 0
    fi
    if [[ ! -t 0 ]]; then
        echo "No terminal to ask on - not rebuilding. Run sudo nixos-rebuild switch yourself." >&2
        return 0
    fi
    read -r -p "Run nixos-rebuild switch to apply them? [y/N] " answer
    if [[ "$answer" != "y" && "$answer" != "Y" ]]; then
        echo "Not applied."
        return 0
    fi
    sudo nixos-rebuild switch --flake "$live_dir#$host"
    echo "Applied."
}

# --if-changed (how `just deploy` calls this): when every server file already
# matches /etc/nixos byte for byte there is nothing to test or install, so
# say so and stop - no evaluation, no build, no question.
if $if_changed; then
    same=true
    for f in "${files[@]}"; do
        if ! diff -rq "$repo/$f" "$live_dir/$f" >/dev/null 2>&1; then
            same=false
            break
        fi
    done
    if $same; then
        echo "GLPI server module: same as $live_dir - nothing to install."
        tuning_pending
        exit 0
    fi
    echo "GLPI server module: differs from $live_dir - testing it before anything is installed."
fi

work="$(mktemp -d)"
trap 'chmod -R u+w "$work" 2>/dev/null; rm -rf "$work"' EXIT

cp -r "$live_dir" "$work/live"
rm -rf "$work/live/.git"
cp -r "$work/live" "$work/candidate"
chmod -R u+w "$work/candidate"
for f in "${files[@]}"; do
    rm -rf "${work:?}/candidate/$f"
    cp -r "$repo/$f" "$work/candidate/$f"
done

# What the module decides, as JSON. Every virtual host rather than guessing
# which one is GLPI's: a module change that adds or renames one should show.
apply='c: {
  glpi_package = c.services.glpi.package.outPath;
  mysql_settings = c.services.mysql.settings;
  tmpfiles_glpi = builtins.filter (r: builtins.match ".*(glpi|_log).*" r != null) c.systemd.tmpfiles.rules;
  nginx_vhosts = builtins.mapAttrs (n: v: { listen = v.listen; locations = builtins.attrNames v.locations; }) c.services.nginx.virtualHosts;
}'

for side in live candidate; do
    echo "evaluating $side..." >&2
    nix eval --json "path:$work/$side#nixosConfigurations.$host.config" --apply "$apply" > "$work/$side.json"
done

python3 - "$work/live.json" "$work/candidate.json" <<'PY'
import json, sys
a = json.load(open(sys.argv[1])); b = json.load(open(sys.argv[2]))
diffs = 0
def show(path, x, y):
    global diffs
    if x == y:
        return
    if isinstance(x, dict) and isinstance(y, dict):
        for k in sorted(set(x) | set(y)):
            show(f"{path}.{k}", x.get(k, "<absent>"), y.get(k, "<absent>"))
        return
    diffs += 1
    if isinstance(x, list) and isinstance(y, list):
        print(f"DIFFERS {path}")
        for i in x:
            if i not in y: print(f"   - {i}")
        for i in y:
            if i not in x: print(f"   + {i}")
    else:
        print(f"DIFFERS {path}\n   - {x}\n   + {y}")
for k in a:
    before = diffs
    show(k, a[k], b[k])
    if diffs == before:
        print(f"same    {k}")
print(f"\n{diffs} difference(s) - '-' is the running machine, '+' is what the copy would give.")
PY

echo >&2
echo "building the candidate system (as nixos-rebuild would)..." >&2
nix build --no-link "path:$work/candidate#nixosConfigurations.$host.config.system.build.toplevel"
echo "candidate builds."

untracked=()
for f in "${files[@]}"; do
    if ! git -C "$live_dir" ls-files --error-unmatch "$f" >/dev/null 2>&1; then
        untracked+=("$f")
    fi
done
if ((${#untracked[@]})); then
    echo
    echo "NOT TRACKED in $live_dir - the rebuild cannot see these until added:"
    printf '   sudo git -C %s add %s\n' "$live_dir" "${untracked[*]}"
fi

if ! $install; then
    echo
    echo "Nothing copied. To test and install in one go: just install-nixos"
    exit 0
fi

echo
if [[ ! -t 0 ]]; then
    echo "No terminal to ask on - not installing. Run it in a terminal of your own." >&2
    # Under `just deploy` the dashboard is already deployed by now; failing
    # here would report that deploy as broken when only this half was skipped.
    $if_changed && exit 0
    exit 1
fi
read -r -p "Apply this to $live_dir and switch? [y/N] " answer
if [[ "$answer" != "y" && "$answer" != "Y" ]]; then
    echo "Not applied. Nothing was copied."
    # The module was declined, but settings saved from the dashboard may
    # still be waiting; they get their own question.
    tuning_pending
    exit 0
fi

stamp="$(date +%Y%m%d-%H%M%S)"
sudo cp "$live_dir/glpi.nix" "$live_dir/glpi.nix.bak-$stamp"
for f in "${files[@]}"; do
    sudo rm -rf "${live_dir:?}/$f"
    sudo cp -r "$repo/$f" "$live_dir/$f"
done
sudo git -C "$live_dir" add "${files[@]}"
sudo nixos-rebuild switch --flake "$live_dir#$host"
echo
echo "Installed. Previous glpi.nix kept as $live_dir/glpi.nix.bak-$stamp."
