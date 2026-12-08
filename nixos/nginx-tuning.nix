# Written by glpi-inv. Do not hand-edit: this file is rewritten whole.
#
# nginx settings changed from the dashboard. Importing this file is what
# makes them real, and `nixos-rebuild switch` is what applies them - the
# app cannot, because nginx's config is a read-only store path and nginx
# has no runtime settings interface.
#
# Only settings absent from the generated config, or having a NixOS
# option that replaces them, can appear here. A directive already
# emitted by recommendedGzipSettings, recommendedOptimisation or
# recommendedTlsSettings would be a DUPLICATE, and nginx refuses to
# start on one - so those are not editable rather than being written
# and failing at rebuild.
{ ... }:
{
  services.nginx.appendConfig = ''
    worker_processes 1;
  '';
  services.nginx.commonHttpConfig = ''
    fastcgi_read_timeout 3600s;
  '';
}
