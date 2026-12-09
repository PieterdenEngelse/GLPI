# Shared by the package scripts and install.sh. POSIX sh: dash, bash, busybox.

# The service user, BEFORE files are unpacked, so /etc/glpi-inv/env gets its
# group at unpack time (a package cannot chgrp to a group that does not exist
# yet). sysusers when present - it is what /usr/lib/sysusers.d/glpi-inv.conf
# is for - else useradd.
glpi_inv_ensure_user() {
    if getent passwd glpi-inv >/dev/null 2>&1; then return 0; fi
    if command -v systemd-sysusers >/dev/null 2>&1; then
        systemd-sysusers --inline 'u glpi-inv - "glpi-inv service" /var/lib/glpi-inv /usr/sbin/nologin'
    else
        getent group glpi-inv >/dev/null 2>&1 || groupadd --system glpi-inv
        useradd --system --gid glpi-inv --home-dir /var/lib/glpi-inv --no-create-home \
            --shell /usr/sbin/nologin --comment "glpi-inv service" glpi-inv
    fi
}

glpi_inv_systemd() { [ -d /run/systemd/system ]; }

# First install only: an admin's later chmod/chgrp is theirs to keep.
glpi_inv_fix_perms() {
    chgrp glpi-inv /etc/glpi-inv /etc/glpi-inv/env
    chmod 0750 /etc/glpi-inv
    chmod 0640 /etc/glpi-inv/env
}

glpi_inv_next_steps() {
    cat <<'MSG'

glpi-inv is installed and NOT started: it needs credentials first.
  1. Fill in /etc/glpi-inv/env - the GLPI address and an API client
     (every key is explained in the file).
  2. Check it:   sudo -u glpi-inv glpi-inv check-config --config /etc/glpi-inv/env
  3. Start it:   sudo systemctl enable --now glpi-inv
Then open http://127.0.0.1:3200/ on this machine.
MSG
}

# Run a command as the service user, as the service would run it. runuser,
# setpriv and su are all absent from Fedora 45's base image (checked), so
# systemd-run is the fallback wherever systemd runs; root only as a last
# resort, and said, since root reading the env file proves less than
# glpi-inv reading it.
glpi_inv_as_service_user() {
    if command -v runuser >/dev/null 2>&1; then
        runuser -u glpi-inv -- "$@"
    elif command -v setpriv >/dev/null 2>&1; then
        setpriv --reuid=glpi-inv --regid=glpi-inv --init-groups -- "$@"
    elif glpi_inv_systemd && [ -S /run/dbus/system_bus_socket ] && command -v systemd-run >/dev/null 2>&1; then
        systemd-run --quiet --pipe --wait --collect --uid=glpi-inv --gid=glpi-inv -- "$@"
    elif command -v su >/dev/null 2>&1; then
        su -s /bin/sh glpi-inv -c "$(printf '%s ' "$@")"
    else
        echo "glpi-inv: no runuser/setpriv/su here - checking as root instead"
        "$@"
    fi
}

# After an upgrade: restart only if it was running, then say whether the
# configuration still checks out. Never fails the upgrade.
glpi_inv_after_upgrade() {
    if glpi_inv_systemd; then
        systemctl daemon-reload || true
        systemctl try-restart glpi-inv.service || true
    fi
    if [ -r /etc/glpi-inv/env ]; then
        echo "glpi-inv: checking the configuration after the upgrade:"
        glpi_inv_as_service_user /usr/bin/glpi-inv check-config --config /etc/glpi-inv/env ||
            echo "glpi-inv: check-config reported a problem - see above."
    fi
}
