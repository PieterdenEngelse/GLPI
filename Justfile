# The one definition of every command for this project, as in RERAG and
# nixdash. If a command is worth running twice, it belongs here.
#
# `just` lives in the dev shell, so from outside:
#   nix develop --command just <recipe>

default: build

# Backend only. The frontend is wasm and is built by dx, never by a
# host-target cargo build.
#
# Build the backend.
build:
    cargo build

build-release:
    cargo build --release

# Dioxus dev server with hot reload, for working on the UI.
#
# NEEDS THE BACKEND RUNNING - `just run` in another shell, or the installed
# service. Dioxus.toml forwards /api to 127.0.0.1:3200; without something
# there, every page renders its upstream-error state and the UI you are trying
# to iterate on never appears.
#
# The port is pinned because dx does not document its default and GLPI already
# holds 8080, which is the conventional one.

# Dev server with hot reload on :8099. Needs the backend running.
dev-frontend: css-build
    dx serve --package glpi-inv-frontend --port 8099

# Installs the npm tree first if absent - 34 packages, seconds - so a fresh
# clone is not left guessing why the CSS did not change.
#
# Regenerate the Tailwind/daisyUI stylesheet.
css-build:
    cd frontend/fro && [ -d node_modules ] || npm install --no-audit --no-fund
    cd frontend/fro && npm run css:build

# Depends on css-build deliberately: class names live in the .rs files, so a
# component edit can invalidate output.css without touching any stylesheet,
# and a bundle shipping yesterday's CSS fails silently - it looks like a
# styling mistake rather than a stale artefact.
#
# Build the wasm bundle.
build-frontend: css-build
    dx build --package glpi-inv-frontend
    just prune-bundles target/dx/glpi-inv-frontend/debug/web/public

build-frontend-release: css-build
    dx build --release --package glpi-inv-frontend
    just prune-bundles target/dx/glpi-inv-frontend/release/web/public

# What `deploy` builds: the `deploy` profile in Cargo.toml (release with thin
# LTO, 16 codegen units, incremental). Measured on 2026-12-07 after a small
# change: backend 85 s -> 58 s, frontend 186 s -> 51 s. Binary 7.7 -> 10.0 MB,
# wasm 3.6 -> 3.9 MB.
#
# dx writes a --profile deploy build into the SAME directory as --release
# (target/dx/glpi-inv-frontend/release/), so this and build-frontend-release
# must never run at once - two concurrent builds there broke a deploy on
# 2026-12-07 with wasm_opt "No such file or directory".
#
# Build the backend with the deploy profile.
build-deploy:
    GLPI_INV_GIT_REV=$(git rev-parse --short HEAD)$(git diff --quiet HEAD || echo -dirty) cargo build --profile deploy

# Build the wasm bundle with the deploy profile.
build-frontend-deploy: css-build
    dx build --release --profile deploy --package glpi-inv-frontend
    just prune-bundles target/dx/glpi-inv-frontend/release/web/public

# Delete the bundle artefacts left behind by previous builds.
#
# dx names each build's loader, wasm and stylesheet by content hash and never
# removes the one before it, so its output directory accumulates a full set
# per build - 55 of them by 2026-11-06, 67 MB in release and 33 MB in debug.
# Nothing reads the old ones: index.html names one loader, that loader names
# one wasm, and the wasm names one stylesheet. They mattered because `deploy`
# copies the directory whole, so every deploy carried every bundle ever built
# and ~60 MB of it was dead.
#
# Runs AFTER the build, and keeps exactly what the fresh index.html leads to -
# so it cannot delete what was just produced. Pruning BEFORE the build is the
# obvious shape and the wrong one: dx would then have to re-emit a bundle it
# may well consider up to date, and a skipped re-emit leaves no bundle at all.

# Drop bundles from previous builds out of a dx output directory.
prune-bundles dir:
    #!/usr/bin/env bash
    set -euo pipefail
    d="{{dir}}"
    [ -d "$d/assets" ] || { echo "no assets/ under $d - nothing to prune"; exit 0; }

    # Follow the chain rather than assuming newest-wins: a release and a debug
    # build can land in either order, and mtime is not what the page loads.
    js=$(grep -o 'glpi-inv-frontend[^"]*\.js' "$d/index.html" | head -1)

    # A debug build is shaped differently: dx leaves the loader unhashed and
    # keeps no wasm under assets/ at all, so there is no chain to follow. That
    # directory is never deployed and `just clean` removes it, so skip it by
    # name - which keeps any OTHER unresolvable chain an error rather than
    # quietly doing nothing.
    if [ "$js" = "glpi-inv-frontend.js" ]; then
        echo "$d: debug-shaped bundle (unhashed loader, no wasm in assets/) - not pruned"
        exit 0
    fi

    wasm=$(grep -ao 'glpi-inv-frontend_bg-[A-Za-z0-9]*\.wasm' "$d/assets/$js" | head -1)
    css=$(grep -ao 'output-[A-Za-z0-9]*\.css' "$d/assets/$wasm" | head -1)

    # Refuse rather than guess. An empty name here would make the find below
    # match the live bundle too and delete the whole directory's contents.
    if [ -z "$js" ] || [ -z "$wasm" ] || [ -z "$css" ]; then
        echo "could not resolve the live bundle (js=$js wasm=$wasm css=$css)" >&2
        exit 1
    fi

    before=$(du -sm "$d" | cut -f1)
    find "$d/assets" -maxdepth 1 -type f \
        \( -name 'glpi-inv-frontend-*.js' \
           -o -name 'glpi-inv-frontend_bg-*.wasm' \
           -o -name 'output-*.css' \) \
        ! -name "$js" ! -name "$wasm" ! -name "$css" -delete
    echo "$d: ${before} MB -> $(du -sm "$d" | cut -f1) MB (kept $js, $wasm, $css)"

# Cross-compile the backend for Windows (installer plan, phase 1). Its own
# dev shell (fenix toolchain + mingw, see flake.nix) and its own target dir,
# so the everyday build cache is untouched. Callable from inside the default
# shell too: it starts the windows shell itself.
#
# Build the backend for x86_64-pc-windows-gnu.
build-windows:
    nix develop .#windows --command cargo build -p glpi-inv-backend --target x86_64-pc-windows-gnu --target-dir target/win

# Render every installer's file list from dist/files.toml into dist/gen/
# (installer plan 2.7c): nfpm contents, the WiX fragment, install.sh's file
# section, the tarball manifest. dist-gen has its own Cargo.lock on purpose -
# see its Cargo.toml.
#
# Render installer file lists from dist/files.toml.
dist-gen:
    cargo run -q --manifest-path tools/dist-gen/Cargo.toml -- .

# The NixOS module's VM test and the Home Manager module's check (installer
# plan phase 5). The VM boots under KVM; the first run builds the release
# package, so it is minutes, not seconds.
#
# Test the NixOS and Home Manager modules.
check-modules:
    nix build .#checks.x86_64-linux.hm-module .#checks.x86_64-linux.nixos-module .#checks.x86_64-linux.nixos-module-switch -L --no-link

# Stage the Linux release inputs into dist/stage/linux: the static binary
# (UI embedded) and the env template it prints. Both are what dist/files.toml
# calls @bin and @env-template.
#
# Build and stage the static Linux binary and env template.
dist-stage-linux:
    nix build .#glpi-inv-static -o result-static
    mkdir -p dist/stage/linux
    install -m755 result-static/bin/glpi-inv dist/stage/linux/glpi-inv
    dist/stage/linux/glpi-inv print-env-template --os linux > dist/stage/linux/env

# .deb, .rpm and Arch packages (nfpm), the tarball with install.sh, and the
# PKGBUILD, into dist/out/ (installer plan 4.2-4.4). `release` is the package
# release number; the install tests build a 2 to exercise a real upgrade.
#
# Build the Linux packages and tarball into dist/out.
dist-linux release="1": dist-gen dist-stage-linux
    #!/usr/bin/env bash
    set -euo pipefail
    v=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
    rm -rf dist/gen/scripts && mkdir -p dist/gen/scripts dist/out
    # This release's packages only - a glob here once matched the other
    # release's .sha256 (it contains a "2").
    rm -f dist/out/glpi-inv_${v}-{{release}}_amd64.deb dist/out/glpi-inv-${v}-{{release}}.x86_64.rpm \
          dist/out/glpi-inv-${v}-{{release}}-x86_64.pkg.tar.zst
    # nfpm and pacman cannot source a file, so common.sh goes inline.
    for f in dist/linux/scripts/p*.sh; do
        awk -v common=dist/linux/scripts/common.sh \
            '/^#COMMON#$/ { while ((getline l < common) > 0) print l; next } { print }' \
            "$f" > dist/gen/scripts/$(basename "$f")
    done
    cat dist/linux/nfpm.base.yaml dist/gen/nfpm-contents.yaml > dist/gen/nfpm.yaml
    for p in deb rpm archlinux; do
        GLPI_INV_VERSION=$v GLPI_INV_RELEASE={{release}} \
            nfpm package --config dist/gen/nfpm.yaml --packager $p --target dist/out/
    done
    # The tarball: what dist/gen/tarball.tsv lists, plus install.sh and its
    # two helpers. Only for release 1 - a tarball has no release number.
    if [ "{{release}}" = 1 ]; then
        t=glpi-inv-$v-x86_64-linux; d=dist/gen/$t
        rm -rf "$d"; mkdir -p "$d"
        grep -v '^#' dist/gen/tarball.tsv | while IFS=$'\t' read -r from to; do
            mkdir -p "$d/$(dirname "$to")"; cp "$from" "$d/$to"
        done
        cp dist/linux/install.sh dist/linux/scripts/common.sh dist/gen/install-files.sh "$d/"
        chmod 755 "$d/install.sh"
        tar -C dist/gen --owner=0 --group=0 -czf dist/out/$t.tar.gz $t
        sum=$(sha256sum dist/out/$t.tar.gz | cut -d' ' -f1)
        (cd dist/out && sha256sum $t.tar.gz > $t.tar.gz.sha256)
        # PKGBUILD + its install hooks, each hook a subshell so a script's
        # set -e / exit cannot reach pacman's own shell.
        sed -e "s/@VERSION@/$v/" -e "s/@RELEASE@/{{release}}/" -e "s/@SHA256@/$sum/" \
            dist/arch/PKGBUILD.in > dist/out/PKGBUILD
        for hook in pre_install:preinstall post_install:postinstall post_upgrade:postupgrade \
                    pre_remove:preremove post_remove:postremove; do
            printf '%s() (\n' "${hook%%:*}"
            grep -v '^#!' dist/gen/scripts/${hook#*:}.sh
            printf ')\n\n'
        done > dist/out/glpi-inv.install
    fi
    ls -l dist/out

# The Windows binary and zip into dist/out, and the MSI's inputs staged
# (installer plan 4.5). The MSI itself is no longer built here: it has a
# setup wizard with a "GLPI server" checkbox, and wixl cannot build dialogs,
# so it is WiX v5 on Windows - scripts/build-msi.ps1, which reads
# dist/stage/windows/glpi-inv.exe and dist/gen/wix-files.wxs (both made
# here; copy dist/stage and dist/gen to the Windows side).
#
# Build the Windows binary and zip; stage the MSI's inputs.
dist-windows: dist-gen
    #!/usr/bin/env bash
    set -euo pipefail
    v=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
    nix build .#glpi-inv-windows -o result-windows
    mkdir -p dist/stage/windows dist/out
    install -m644 result-windows/bin/glpi-inv.exe dist/stage/windows/glpi-inv.exe
    # No env file in the MSI or zip: secure-config / install-service create
    # it from the template when absent (backend/src/winsvc.rs says why).
    # The zip, for installing without the MSI: install-service does what the
    # MSI's ServiceInstall + secure-config do.
    z=$PWD/dist/out/glpi-inv-$v-windows-x64.zip; rm -f "$z"
    (cd dist/stage/windows && zip -q "$z" glpi-inv.exe) && zip -qj "$z" README.md
    (cd dist/out && sha256sum glpi-inv-$v-windows-x64.zip > glpi-inv-$v-windows.sha256)
    ls -l dist/out/glpi-inv-$v-*
    echo "MSI: on Windows, with dist/stage and dist/gen copied over: scripts\\build-msi.ps1 (and -Version <v+1> for the upgrade test)"

# The Windows artefacts under Wine: the .exe, the MSI's install, service,
# custom action, upgrade and uninstall, and the zip's install-service. The
# two MSIs (current version and patch + 1) are built on Windows by
# scripts/build-msi.ps1 and copied into dist/out first. Only the dashboard
# feature (ADDLOCAL=Main): the GLPI server feature runs PowerShell, which
# Wine has not got. Wine is not Windows - docs/windows-checklist.md is the
# real test, on Windows.
#
# Smoke-test the MSI and zip under Wine.
test-windows:
    #!/usr/bin/env bash
    set -euo pipefail
    v=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
    up=${v%.*}.$(( ${v##*.} + 1 ))   # the upgrade MSI: current patch + 1
    just dist-windows
    GLPI_INV_PREV=$(ls -1dt dist/releases/*/ 2>/dev/null | head -1) GLPI_INV_UPGRADE_VERSION=$up \
        nix shell --inputs-from . nixpkgs#wineWow64Packages.stable nixpkgs#unzip --command ./scripts/test-windows.sh

# Install tests in containers with systemd as PID 1 (installer plan 5):
# package install/upgrade/remove, the tarball's install.sh, and (arch) the
# PKGBUILD. Rootless podman, nothing system-wide configured; images cached in
# ~/.cache/glpi-inv-containers. Builds both releases it needs first.
#
# Test the Linux packages in containers: debian ubuntu fedora opensuse arch, or all.
test-install distro="all": dist-linux (dist-linux "2")
    GLPI_INV_PREV=$(ls -1dt dist/releases/*/ 2>/dev/null | head -1) ./scripts/test-install.sh {{distro}}

# Clippy for the Windows target: winsvc.rs and every #[cfg(windows)] path,
# which `gate-rust` (host target) never compiles.
#
# Lint the Windows build.
lint-windows:
    nix develop .#windows --command cargo clippy -p glpi-inv-backend --target x86_64-pc-windows-gnu --target-dir target/win -- -D warnings

# Every release artefact, built from a COMMIT - never the working tree - into
# dist/releases/<version>-<rev>/ (installer plan, phase 8). A git worktree
# of `rev` is made, `just dist-linux` and `just dist-windows` run there, and
# the results are kept with SHA256SUMS and a RELEASE stamp. The working tree
# may hold anyone's uncommitted work (it did: another session's admin.rs),
# and a release must contain exactly the commit it names.
#
# Kept releases are what the upgrade tests install first (N -> N+1).
#
# Build every release artefact from a commit (default HEAD).
dist rev="HEAD":
    #!/usr/bin/env bash
    set -euo pipefail
    r=$(git rev-parse --short "{{rev}}")
    v=$(git show "$r:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -1)
    out=$PWD/dist/releases/$v-$r
    [ ! -e "$out" ] || { echo "$out already exists - remove it to rebuild" >&2; exit 1; }
    wt=$(mktemp -d)/glpi-inv-$r
    git worktree add --detach --quiet "$wt" "$r"
    trap 'git worktree remove --force "$wt"' EXIT
    echo "building $v from $r in $wt"
    (cd "$wt" && just dist-linux 1 && just dist-windows)
    mkdir -p "$out"
    find "$wt/dist/out" -maxdepth 1 -type f -exec cp {} "$out/" \;
    rm -f "$out"/*.sha256
    printf 'version %s\nrev %s\nbuilt %s\n' "$v" "$(git rev-parse "$r")" "$(date -u +%FT%TZ)" > "$out/RELEASE"
    (cd "$out" && sha256sum glpi-inv* PKGBUILD glpi-inv.install > SHA256SUMS)
    echo "release $v ($r) in $out:"; ls -1 "$out"

# Everything, launching nothing.
build-all: build-release build-frontend-release

# Run the backend. Needs GLPI_CLIENT_ID and GLPI_CLIENT_SECRET in the
# environment - it refuses to start without them rather than failing later
# with a confusing 401 from GLPI.
#
# Run the backend. Needs credentials in the environment.
run:
    cargo run

# Probe GLPI's API directly, bypassing the backend and the browser. The fast
# answer to "is it GLPI or is it us".
#
# GET a GLPI API path and print the JSON.
probe path="Inventory/Agent":
    cargo run -p glpi-cli -- {{path}}

# GET a legacy v1 path and print the JSON. v1 serves GLPI's tables almost raw,
# so this is how the inventory pages' collections are inspected -
# Item_SoftwareVersion, NetworkPort, IPAddress and the catalogues they join to.
#
# Use `probe` unless v2.3 genuinely cannot answer; see CLAUDE.md for which is
# which. One generous range, and it refuses a partial collection rather than
# printing a short list as a whole one.
probe-v1 path="SoftwareVersion":
    cargo run -p glpi-cli -- --v1 {{path}}

# GET an HL v3.0 path and print the JSON.
#
# v3.0 is NOT a superset of v2.3 - 42 routes are removed at 3.0 - so this is
# for the handful of things v2.3 has no equivalent for, which on 12.0.1 means
# the four Security/LoginSession routes and the generic {itemtype}/{id}/Infocom
# ones. A GLPI that does not serve v3 answers 404; `curl -s $GLPI_URL/api.php`
# lists what the install actually serves, and is worth reading before assuming
# a version exists on it.
#
#   just probe-v3 Security/LoginSession/My
probe-v3 path="Security/LoginSession/My":
    cargo run -p glpi-cli -- --v3 {{path}}

# Regenerate the right -> (tab, group) map the Rights page groups by.
#
# Needs the glpi user, so it is the one recipe here you cannot run as yourself:
# GLPI's getRightsForForm() reaches $DB->listFields(), so it needs the full
# bootstrap, which reads config/ - glpi-owned. See the script's header for why
# parsing the PHP instead does not work.
#
# Re-run after a GLPI upgrade. If you forget, the Rights page says so rather
# than mis-filing anything: rights the map does not cover are listed under
# "Not on the profile form", and map entries GLPI no longer has are flagged
# stale. An unchanged GLPI produces no diff.
#
# Both store paths are read out of the glpi-console wrapper rather than pinned,
# so this keeps working across GLPI rebuilds.

# Regenerate the Rights page grouping. Needs the glpi user.
right-taxonomy:
    #!/usr/bin/env bash
    set -euo pipefail
    src=$(grep -oE '/nix/store/[a-z0-9]+-glpi-[0-9.]+' /run/current-system/sw/bin/glpi-console | head -1)
    php=$(grep -oE '/nix/store/[a-z0-9]+-php-with-extensions-[0-9.]+/bin/php' /run/current-system/sw/bin/glpi-console | head -1)
    [ -n "$src" ] && [ -n "$php" ] || { echo "could not locate GLPI or php from the glpi-console wrapper" >&2; exit 1; }
    out=backend/src/glpi/right_taxonomy.json
    # Via a temp file, with the trap armed BEFORE anything can fail: a failed
    # dump must neither truncate the committed map nor leave a stale .tmp that
    # the next run would mistake for output.
    trap 'rm -f "$out.tmp"' EXIT
    # display_errors=stderr matters: PHP writes fatals to STDOUT by default, and
    # stdout here is the output file - so an error would land silently inside
    # right_taxonomy.json.tmp instead of on the terminal.
    sudo -u glpi env GLPI_SRC="$src" GLPI_CONFIG_DIR=/var/lib/glpi/config GLPI_VAR_DIR=/var/lib/glpi/files GLPI_MARKETPLACE_DIR=/var/lib/glpi/marketplace "$php" -d display_errors=stderr -d error_reporting=E_ALL scripts/dump-glpi-right-taxonomy.php > "$out.tmp"
    [ -s "$out.tmp" ] || { echo "dump produced nothing" >&2; exit 1; }
    mv "$out.tmp" "$out"
    echo "wrote $out ($(grep -c '"right"' "$out") entries)"

# Test the repo's GLPI server module against this machine before copying it
# into /etc/nixos: evaluates and builds a candidate system as you, compares it
# with the running one, and names files the copy would leave untracked. No
# root, no change to the system. See scripts/check-nixos.sh.
check-nixos:
    ./scripts/check-nixos.sh

# The same check, then - only if the candidate builds, and only on an
# explicit "y" - copy into /etc/nixos, git add, and nixos-rebuild switch.
# Asks for sudo. The one command for getting a repo change onto this machine.
install-nixos:
    ./scripts/check-nixos.sh --install

fmt:
    cargo fmt --all

# Fast checks, for docs and comment changes.
gate:
    cargo fmt --all -- --check
    cargo test
    # Source check, not a test, because what it guards is a RENDERED width and
    # the frontend's tests do not run under `cargo test` anyway - the crate is
    # a wasm target, same reason clippy needs its own line in gate-rust below.
    just check-info-tabs

# Info panels whose tab strip would scroll. See the script's own docstring.
check-info-tabs:
    ./scripts/check-info-tabs.py

# The above plus clippy, for Rust code paths. Slower.
gate-rust: gate
    cargo clippy --all-targets -- -D warnings
    # The embed-ui path (api/embedded.rs) compiles only with the feature, so
    # the line above never sees it. Any existing directory satisfies the
    # compile-time GLPI_INV_UI_DIR for a lint; what gets embedded is moot.
    GLPI_INV_UI_DIR=$PWD/frontend/fro/assets cargo clippy -p glpi-inv-backend --features embed-ui -- -D warnings
    # The frontend is NOT covered by the line above. `default-members` is the
    # backend, and the frontend is a wasm target, so a root clippy never
    # compiles it - this recipe reported green while the UI was broken until
    # this line existed. Same reason `cargo test` above only runs backend
    # tests.
    cargo clippy -p glpi-inv-frontend --target wasm32-unknown-unknown -- -D warnings

# Copy the release binary and bundle to ~/.local/lib/glpi-inv, where the
# systemd unit expects them. Deliberately a copy and not a symlink into
# target/: the point is that `just clean` cannot reach what is running.
#
# GLPI_INV_STATIC_DIR in ~/.config/glpi-inv/env must name the web/ directory
# below - without it the binary looks for a bundle beside its own path, finds
# none there, and serves the API with no page.
#
# Install binary + bundle to ~/.local/lib and restart the service.
deploy: build-deploy build-frontend-deploy
    mkdir -p ~/.local/lib/glpi-inv
    # Copy beside the target and rename over it, never straight onto it.
    # Writing to the path the running service is executing fails outright
    # with ETXTBSY ("Text file busy"); rename(2) is atomic and the live
    # process keeps its own inode until the restart below swaps it.
    cp target/deploy/glpi-inv-backend ~/.local/lib/glpi-inv/.backend.new
    mv -f ~/.local/lib/glpi-inv/.backend.new ~/.local/lib/glpi-inv/glpi-inv-backend
    # Beside the binary, because that is the first place db_restart::script_path
    # looks. Without it the restart links answer 500 - the installed service has
    # no working directory the repo copy could be found from.
    cp scripts/db-restart.sh ~/.local/lib/glpi-inv/.db-restart.sh.new
    chmod 0755 ~/.local/lib/glpi-inv/.db-restart.sh.new
    mv -f ~/.local/lib/glpi-inv/.db-restart.sh.new ~/.local/lib/glpi-inv/db-restart.sh
    # Same reason, for the "copy db to testdb" button: without it the button
    # answers 500 on the installed service.
    cp scripts/db-copy-test.sh ~/.local/lib/glpi-inv/.db-copy-test.sh.new
    chmod 0755 ~/.local/lib/glpi-inv/.db-copy-test.sh.new
    mv -f ~/.local/lib/glpi-inv/.db-copy-test.sh.new ~/.local/lib/glpi-inv/db-copy-test.sh
    # Staged beside the live directory but NOT swapped in yet - the swap is
    # after the restart, below.
    rm -rf ~/.local/lib/glpi-inv/web.new
    cp -r target/dx/glpi-inv-frontend/release/web/public ~/.local/lib/glpi-inv/web.new
    # Before the bundle swap, not after, and the order is the whole point.
    # The binary is already renamed into place above, so this is what makes
    # the new code live. Swapping the bundle first leaves a window where the
    # NEW page is served by the OLD process: the page calls a route that
    # process does not have, the SPA fallback answers index.html with 200,
    # and the frontend reports "error decoding response body" - reached the
    # backend, got a web page. Observed on 2026-11-18. This way round the
    # window holds the old page against the new process, which is harmless:
    # an old page simply does not call a route it has never heard of.
    systemctl --user restart glpi-inv.service
    # Rotate rather than delete-then-copy: ServeDir resolves the path per
    # request, so removing the directory first leaves a window in which every
    # page 404s while the service still reports healthy.
    rm -rf ~/.local/lib/glpi-inv/web.old
    if [ -d ~/.local/lib/glpi-inv/web ]; then mv ~/.local/lib/glpi-inv/web ~/.local/lib/glpi-inv/web.old; fi
    mv ~/.local/lib/glpi-inv/web.new ~/.local/lib/glpi-inv/web
    rm -rf ~/.local/lib/glpi-inv/web.old
    # Then the GLPI server half, so one command covers both. When the repo's
    # glpi.nix and the files beside it match /etc/nixos this prints one line
    # and costs nothing; when they differ it tests the candidate system,
    # shows what would change and installs only on an explicit "y".
    ./scripts/check-nixos.sh --if-changed --install

# Only the page: build the bundle and swap it in, no backend build and no
# restart. Safe ONLY when the backend has not changed since the last full
# deploy - a page that calls a route the running backend lacks gets
# index.html back from the SPA fallback ("error decoding response body").
# When in doubt, `just deploy`.
#
# Install a new bundle only, without restarting the service.
deploy-frontend: build-frontend-deploy
    rm -rf ~/.local/lib/glpi-inv/web.new
    cp -r target/dx/glpi-inv-frontend/release/web/public ~/.local/lib/glpi-inv/web.new
    # Rotate, never delete-then-copy: see the same lines in `deploy`.
    rm -rf ~/.local/lib/glpi-inv/web.old
    if [ -d ~/.local/lib/glpi-inv/web ]; then mv ~/.local/lib/glpi-inv/web ~/.local/lib/glpi-inv/web.old; fi
    mv ~/.local/lib/glpi-inv/web.new ~/.local/lib/glpi-inv/web
    rm -rf ~/.local/lib/glpi-inv/web.old

clean:
    cargo clean
    rm -rf frontend/fro/dist
