<?php
// Creates the OAuth client glpi-inv logs in with, and prints
// "<identifier> <secret>". Run by glpi-server.ps1 once, on the first install.
//
// GLPI has no console command for OAuth clients (12.0.1), so this writes the
// row the way OAuthClient::prepareInputForAdd() would: identifier and secret
// are bin2hex(random_bytes(32)) (Server::ID_SECRET_LENGTH_BYTES), the secret
// is stored encrypted by GLPIKey::encrypt() - base64(nonce . xchacha20poly1305
// (secret, ad = nonce, key = config/glpicrypt.key)) - and grants, scopes and
// redirect_uri are JSON. glpi-inv needs the "password" grant (a
// client_credentials token has no user, and GLPI's router requires one -
// backend/src/glpi/mod.rs) and the "api" scope.
//
// usage: GLPI_SETUP_DB_PASSWORD=... php new-oauth-client.php <GLPI config dir> [db host] [db name] [db user]
// The password comes from glpi-server.ps1's credentials file, through the
// environment rather than the command line.

$db_pass = getenv('GLPI_SETUP_DB_PASSWORD');
if ($argc < 2 || $db_pass === false) {
    fwrite(STDERR, "usage: GLPI_SETUP_DB_PASSWORD=... php new-oauth-client.php <config dir> [host] [db] [user]\n");
    exit(2);
}
$config_dir = $argv[1];
$db_host = $argv[2] ?? '127.0.0.1';
$db_name = $argv[3] ?? 'glpi';
$db_user = $argv[4] ?? 'glpi';

$key = @file_get_contents($config_dir . '/glpicrypt.key');
if ($key === false || strlen($key) !== SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_KEYBYTES) {
    fwrite(STDERR, "cannot read a valid key from $config_dir/glpicrypt.key\n");
    exit(1);
}

$identifier = bin2hex(random_bytes(32));
$secret = bin2hex(random_bytes(32));
$nonce = random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_NPUBBYTES);
$encrypted = base64_encode($nonce . sodium_crypto_aead_xchacha20poly1305_ietf_encrypt($secret, $nonce, $nonce, $key));

mysqli_report(MYSQLI_REPORT_ERROR | MYSQLI_REPORT_STRICT);
$db = new mysqli($db_host, $db_user, $db_pass, $db_name);
$db->set_charset('utf8mb4');
$st = $db->prepare(
    'INSERT INTO glpi_oauthclients
       (identifier, name, comment, secret, redirect_uri, grants, scopes, is_active, is_confidential, date_creation, date_mod)
     VALUES (?, ?, ?, ?, ?, ?, ?, 1, 1, NOW(), NOW())'
);
$name = 'glpi-inv';
$comment = 'Created by the glpi-inv installer for the glpi-inv dashboard (password grant, api scope).';
$redirect = json_encode(['/api.php/oauth2/redirection']);
$grants = json_encode(['password']);
$scopes = json_encode(['api']);
$st->bind_param('sssssss', $identifier, $name, $comment, $encrypted, $redirect, $grants, $scopes);
$st->execute();

echo $identifier, ' ', $secret, "\n";
