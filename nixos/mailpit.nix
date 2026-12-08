# Mailpit: a mail catcher for testing GLPI's notifications. Nothing is sent
# on: every message GLPI sends to SMTP 127.0.0.1:1025 lands only in the web
# page at http://127.0.0.1:8025. Both bound to localhost.
{ ... }:
{
  services.mailpit.instances.glpi = {
    listen = "127.0.0.1:8025";
    smtp = "127.0.0.1:1025";
    max = 500; # messages kept; oldest dropped beyond this
  };
}
