# OpenLDAP directory for GLPI logins. Plan: ~/docs/gl-ldap-plan.md (option B),
# GLPI side: ~/docs/gl-ldap.md.
#
# Loopback only (127.0.0.1:389 + the ldapi socket). GLPI runs on this box, so
# the bind password never leaves it and TLS is not needed. Before opening this
# to the LAN, add a certificate and switch to ldaps:// or StartTLS.
#
# The DATA is not declarative. services.openldap.declarativeContents wipes and
# reloads the database on every start, which would undo password changes and
# GLPI-driven edits. The tree is loaded once by
# ~/nixos-staging/openldap-seed.sh instead; this file only holds the server's
# configuration (cn=config), which is regenerated on every start.
#
# Admin access has no password: root over the ldapi socket is mapped to
# `manage` (SASL EXTERNAL), e.g.
#   sudo ldapsearch -Y EXTERNAL -H ldapi:/// -b dc=example,dc=local
{ pkgs, ... }:

let
  suffix = "dc=example,dc=local";
  # root via ldapi, identified by its uid/gid (SASL EXTERNAL)
  rootPeer = "gidNumber=0+uidNumber=0,cn=peercred,cn=external,cn=auth";
in
{
  services.openldap = {
    enable = true;
    urlList = [ "ldap://127.0.0.1/" "ldapi:///" ];

    settings = {
      attrs.olcLogLevel = [ "stats" ];

      children = {
        # argon2 for userPassword hashes; the module ships with openldap
        # (lib/modules/argon2.so). Overlays such as memberof are built in.
        "cn=module{0}".attrs = {
          objectClass = "olcModuleList";
          cn = "module{0}";
          olcModulePath = "${pkgs.openldap}/lib/modules";
          olcModuleLoad = [ "{0}argon2" ];
        };

        "cn=schema".includes = [
          "${pkgs.openldap}/etc/schema/core.ldif"
          "${pkgs.openldap}/etc/schema/cosine.ldif"
          "${pkgs.openldap}/etc/schema/inetorgperson.ldif"
        ];

        "olcDatabase={-1}frontend".attrs = {
          objectClass = [ "olcDatabaseConfig" "olcFrontendConfig" ];
          olcDatabase = "{-1}frontend";
          # what ldappasswd stores when it sets a password
          olcPasswordHash = "{ARGON2}";
        };

        "olcDatabase={0}config".attrs = {
          objectClass = "olcDatabaseConfig";
          olcDatabase = "{0}config";
          olcAccess = [ "{0}to * by dn.exact=${rootPeer} manage by * none" ];
        };

        "olcDatabase={1}mdb" = {
          attrs = {
            objectClass = [ "olcDatabaseConfig" "olcMdbConfig" ];
            olcDatabase = "{1}mdb";
            olcDbDirectory = "/var/lib/openldap/data";
            olcSuffix = suffix;
            # refint makes its fixes as the root DN and does nothing without
            # one (tested). Root over ldapi, no olcRootPW: nobody can bind
            # as it over the network.
            olcRootDN = rootPeer;
            olcDbIndex = [
              "objectClass eq"
              "uid eq"
              "cn eq"
              "member eq"
              "memberOf eq"
              "entryUUID eq"
            ];
            olcAccess = [
              # root over ldapi: full control, then fall through
              "{0}to * by dn.exact=${rootPeer} manage by * break"
              # passwords: users change their own, anyone may bind, nobody reads
              "{1}to attrs=userPassword by self write by anonymous auth by * none"
              # everything else: GLPI's bind account and the entry itself read
              "{2}to * by dn.exact=\"cn=svc-glpi,ou=services,${suffix}\" read by self read by * none"
            ];
          };

          # memberOf on users, kept in step with groupOfNames.member, so GLPI
          # can filter logins on (memberOf=cn=glpi-users,...).
          children."olcOverlay={0}memberof".attrs = {
            objectClass = [ "olcOverlayConfig" "olcMemberOf" ];
            olcOverlay = "{0}memberof";
            olcMemberOfRefInt = "TRUE";
            olcMemberOfGroupOC = "groupOfNames";
            olcMemberOfMemberAD = "member";
            olcMemberOfMemberOfAD = "memberOf";
          };

          # memberof's RefInt only fixes memberOf. Without this, a deleted or
          # renamed user stays in every group's `member` list (tested).
          # groupOfNames needs at least one member, so a group whose last
          # member goes gets the placeholder DN below instead of failing.
          children."olcOverlay={1}refint".attrs = {
            objectClass = [ "olcOverlayConfig" "olcRefintConfig" ];
            olcOverlay = "{1}refint";
            olcRefintAttribute = "member";
            olcRefintNothing = "cn=nobody,${suffix}";
          };
        };
      };
    };
  };
}
