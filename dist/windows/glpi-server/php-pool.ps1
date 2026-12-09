# The glpi-php service's process (run by WinSW as NT SERVICE\glpi-php).
#
# Windows has no php-fpm, and php-cgi on Windows serves ONE request at a time
# (PHP_FCGI_CHILDREN is ignored there). GLPI's pages fire several AJAX
# requests at once, so a single php-cgi would serialise them. This keeps
# $Workers php-cgi processes listening on consecutive loopback ports - nginx
# balances over them (upstream "php" in nginx.conf) - and restarts any that
# exits.
#
# It is also GLPI's cron, the job glpi.nix gives a minutely systemd timer:
# front/cron.php once a minute, as the same account that serves the pages.
#
# Stopping the service: WinSW ends this process and its children.
param(
    [Parameter(Mandatory)] [string] $PhpDir,
    [Parameter(Mandatory)] [string] $GlpiDir,
    [int] $Workers = 4,
    [int] $BasePort = 9100
)
$ErrorActionPreference = 'Stop'

$env:PHPRC = $PhpDir
# Without it PHP's OpenSSL cannot make keys on Windows (glpi-server.ps1 says more).
$env:OPENSSL_CONF = Join-Path $PhpDir 'extras\ssl\openssl.cnf'
# 0 = never exit after N requests (php-cgi's default is 500, and every exit
# would be a refused connection until the restart below).
$env:PHP_FCGI_MAX_REQUESTS = '0'

$cgi = Join-Path $PhpDir 'php-cgi.exe'
$php = Join-Path $PhpDir 'php.exe'
$cron = Join-Path $GlpiDir 'front\cron.php'

function Start-Worker([int] $port) {
    Start-Process -FilePath $cgi -ArgumentList '-b', "127.0.0.1:$port" -NoNewWindow -PassThru
}

$pool = @{}
for ($i = 0; $i -lt $Workers; $i++) {
    $port = $BasePort + $i
    $pool[$port] = Start-Worker $port
    Write-Output "$(Get-Date -Format s) php-cgi listening on 127.0.0.1:$port (pid $($pool[$port].Id))"
}

$nextCron = (Get-Date).AddSeconds(30)
$cronProc = $null
while ($true) {
    foreach ($port in @($pool.Keys)) {
        if ($pool[$port].HasExited) {
            Write-Output "$(Get-Date -Format s) php-cgi on port $port exited ($($pool[$port].ExitCode)), restarting"
            $pool[$port] = Start-Worker $port
        }
    }
    # Not -Wait: a long cron run must not hold up the restarts above. A run
    # still going at the next minute is left to finish, as a timer would.
    if ($cronProc -and $cronProc.HasExited) {
        if ($cronProc.ExitCode -ne 0) { Write-Output "$(Get-Date -Format s) cron.php exited $($cronProc.ExitCode)" }
        $cronProc = $null
    }
    if (-not $cronProc -and (Get-Date) -ge $nextCron) {
        $nextCron = (Get-Date).AddSeconds(60)
        $cronProc = Start-Process -FilePath $php -ArgumentList "`"$cron`"" -WorkingDirectory $GlpiDir -NoNewWindow -PassThru
    }
    Start-Sleep -Seconds 2
}
