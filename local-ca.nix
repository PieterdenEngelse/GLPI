# A small certificate authority for this box, so local services get proper
# TLS certificates: a CA that only signs, and per-service server certificates
# with CA:FALSE. rustls (used by the ldap app and glpi-inv) refuses a
# certificate that is both a CA and a server's own (CaUsedAsEndEntity), which
# is what glpi.nix generates today; this CA is the way out of that.
#
# Clients trust ONE file, /var/lib/local-ca/ca.pem. Every service cert signed
# by it is then trusted too, and can be renewed without touching clients.
#
# Generated AT RUNTIME, not in a derivation: anything in the Nix store is
# world-readable, fine for a certificate, fatal for a private key.
#
#   /var/lib/local-ca/ca.pem      0644  the trust anchor, hand it to clients
#   /var/lib/local-ca/ca-key.pem  0600  root only; signs service certs
#
# Generated only when missing: regenerating would invalidate every copy of
# ca.pem already handed out. Undo: remove this file's import and the unit,
# then `rm -r /var/lib/local-ca`.
{ pkgs, ... }:

{
  systemd.services.local-ca = {
    description = "Create this box's local certificate authority";
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
    };
    path = [ pkgs.openssl pkgs.coreutils ];
    script = ''
      set -eu
      dir=/var/lib/local-ca
      install -d -m 0755 "$dir"
      if [ -f "$dir/ca.pem" ] && [ -f "$dir/ca-key.pem" ]; then
        echo "CA already present, leaving it alone"
      else
        umask 077
        # 20 years: the CA outlives the service certs it signs, and an
        # expired trust anchor breaks every client at once.
        openssl req -x509 -newkey rsa:4096 -sha256 -days 7300 -nodes \
          -keyout "$dir/ca-key.pem" -out "$dir/ca.pem" \
          -subj "/CN=nixos local CA" \
          -addext "basicConstraints=critical,CA:TRUE,pathlen:0" \
          -addext "keyUsage=critical,keyCertSign,cRLSign"
      fi
      chmod 0644 "$dir/ca.pem"
      chown root:root "$dir/ca-key.pem"
      chmod 0600 "$dir/ca-key.pem"
    '';
  };
}
