# The MSI's "GLPI server" feature: GLPI on this PC, served at
# http://localhost:8080 - the address glpi-inv already defaults to - with the
# same parts glpi.nix uses on NixOS: GLPI 12, PHP 8.4, MariaDB, nginx.
#
#   glpi-server.ps1 install [step]  download (pinned + sha256-checked), set up, start;
#                               step = one of $Steps below (default: all, in order)
#   glpi-server.ps1 uninstall   stop and remove services and programs, KEEP data
#   glpi-server.ps1 rollback    uninstall; and remove data an install just created
#
# Run by the MSI as SYSTEM (custom actions in dist/windows/glpi-inv.wxs); it
# can also be run by hand from an Administrator PowerShell.
#
# Where things go:
#   %ProgramFiles%\glpi-inv\server\   this script, its manifest (the MSI's files)
#   %ProgramFiles%\GLPI\              php, mariadb, nginx, glpi, services\ (downloaded)
#   %ProgramData%\GLPI\               the data: database, GLPI config/files, logs,
#                                     credentials.txt. Never removed by uninstall.
#
# Not %ProgramData%\glpi-inv: glpi-inv's secure-config resets every ACL below
# that folder on each install (backend/src/winsvc.rs), and GLPI's data needs
# its own - each service account may write only its own part.
#
# Services, each under its own virtual account (NT SERVICE\<name>), automatic:
#   glpi-mariadb  MariaDB on 127.0.0.1:3306 (mysqld's own service code)
#   glpi-php      php-pool.ps1 under WinSW: php-cgi on 127.0.0.1:9100-9103 + GLPI cron
#   glpi-nginx    nginx under WinSW: 127.0.0.1:8080 and [::1]:8080
#
# install is idempotent: a program whose version already matches is kept, an
# existing database is updated (database:update), never reinstalled, and the
# accounts, OAuth client and passwords are created once - on the first run -
# and then read back from credentials.txt.
param(
    [Parameter(Position = 0)] [ValidateSet('install', 'uninstall', 'rollback')] [string] $Action = 'install',
    # install only: one step (the MSI runs them one by one), or all of them
    [Parameter(Position = 1)] [ValidateSet('all', 'prepare', 'php', 'mariadb', 'nginx', 'winsw', 'glpi',
        'database', 'schema', 'accounts', 'php-service', 'web', 'connect')] [string] $Step = 'all'
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# GLPI's console and MariaDB write UTF-8; read it as such ("…", not "â€¦")
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false

$Here = $PSScriptRoot
$Prog = Join-Path $env:ProgramFiles 'GLPI'
$Data = Join-Path $env:ProgramData 'GLPI'
$GlpiInvEnv = Join-Path $env:ProgramData 'glpi-inv\env'
$Manifest = Get-Content -Raw (Join-Path $Here 'glpi-server.json') | ConvertFrom-Json
# PHP's OpenSSL on Windows looks for openssl.cnf where none is installed, and
# without one openssl_pkey_new() fails - "error:80000003:system library::No
# such process" - which broke database:install at "Generating security keys".
# The PHP zip ships one; every php this script starts inherits this.
$env:OPENSSL_CONF = Join-Path $Prog 'php\extras\ssl\openssl.cnf'

$HttpPort = 8080
$DbPort = 3306
$PhpBasePort = 9100
$PhpWorkers = 4
$Services = @('glpi-nginx', 'glpi-php', 'glpi-mariadb')   # stop order
$FreshMarker = Join-Path $Data '.created-by-this-install'

# ------------------------------------------------------------------ helpers

$LogFile = $null
# To stdout (the MSI log, through WixQuietExec) and setup.log - NOT to the
# pipeline, or every function that logs would return its log lines.
function Log([string] $msg) {
    $line = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $msg"
    [Console]::Out.WriteLine($line)
    if (-not $script:LogFile) { return }
    # Shared, and never fatal: someone reading setup.log (Get-Content -Wait)
    # at the wrong moment made Add-Content throw, and that rolled back a
    # complete install. A line lost from this file is still in the MSI log.
    try {
        $fs = New-Object IO.FileStream($script:LogFile, [IO.FileMode]::Append, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite)
        try {
            $b = [Text.Encoding]::UTF8.GetBytes("$line`r`n")
            $fs.Write($b, 0, $b.Length)
        } finally { $fs.Dispose() }
    } catch { }
}

# Run a program; throw with its output if it fails. $Secret values are
# masked in the log; -Quiet keeps the output out of the log entirely.
function Exec([string] $exe, [string[]] $argList, [string[]] $Secret = @(), [int[]] $OkCodes = @(0), [switch] $Quiet) {
    $shown = ($argList | ForEach-Object { $a = $_; foreach ($s in $Secret) { if ($s) { $a = $a.Replace($s, '***') } }; $a }) -join ' '
    Log "> $(Split-Path -Leaf $exe) $shown"
    # Windows PowerShell 5.1 turns a native program's stderr into error
    # records, which 'Stop' would throw on - the exit code decides instead.
    $ErrorActionPreference = 'Continue'
    $out = & $exe @argList 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    if (-not $Quiet -or $OkCodes -notcontains $code) {
        foreach ($l in $out) { if ($l.Trim()) { $m = $l; foreach ($s in $Secret) { if ($s) { $m = $m.Replace($s, '***') } }; Log "  $m" } }
    }
    if ($OkCodes -notcontains $code) { throw "$(Split-Path -Leaf $exe) exited $code" }
    return $out
}

function New-Password {
    $b = New-Object byte[] 24
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b)
    # hex: no character needs quoting in my.ini, SQL, a URL or the env file
    return -join ($b | ForEach-Object { $_.ToString('x2') })
}

function Write-Utf8([string] $path, [string] $text) {
    [IO.File]::WriteAllText($path, $text, (New-Object Text.UTF8Encoding $false))
}

function Wait-Port([int] $port, [int] $seconds) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until) {
        $c = New-Object Net.Sockets.TcpClient
        try { $c.Connect('127.0.0.1', $port); return } catch { Start-Sleep -Milliseconds 500 } finally { $c.Dispose() }
    }
    throw "nothing is listening on 127.0.0.1:$port after $seconds s"
}

function Test-ServiceExists([string] $name) { [bool](Get-Service -Name $name -ErrorAction SilentlyContinue) }

function Stop-OurServices {
    foreach ($s in $Services) {
        $svc = Get-Service -Name $s -ErrorAction SilentlyContinue
        if ($svc -and $svc.Status -ne 'Stopped') {
            Log "stopping $s"
            Stop-Service -Name $s -Force -ErrorAction SilentlyContinue
            try { $svc.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(60)) } catch { Log "  $s did not stop in 60 s" }
        }
    }
}

function Remove-OurServices {
    foreach ($s in $Services) {
        if (Test-ServiceExists $s) {
            Log "removing service $s"
            & sc.exe delete $s | Out-Null
        }
    }
    # sc delete only marks a service for deletion while a handle is open
    for ($i = 0; $i -lt 20 -and ($Services | Where-Object { Test-ServiceExists $_ }); $i++) { Start-Sleep -Milliseconds 500 }
}

function Read-Credentials {
    $h = @{}
    $f = Join-Path $Data 'credentials.txt'
    if (Test-Path $f) {
        foreach ($l in Get-Content $f) { if ($l -match '^([A-Z0-9_]+)=(.*)$') { $h[$Matches[1]] = $Matches[2] } }
    }
    return $h
}

function Save-Credentials($h) {
    $lines = @(
        '# Written by the glpi-inv installer (GLPI server feature). Only SYSTEM and',
        '# Administrators can read this file. Keep it: a reinstall reads it back.',
        '#',
        '# GLPI_ADMIN_PASSWORD   GLPI login "glpi" (super-admin), http://localhost:8080',
        '# GLPI_INV_USER_*       the read-only GLPI account the glpi-inv dashboard uses',
        '# GLPI_INV_CLIENT_*     its OAuth client (Setup > OAuth clients: glpi-inv)',
        '# GLPI_DB_PASSWORD      MariaDB user glpi (GLPI itself, also in config_db.php)',
        '# GLPI_INV_DB_PASSWORD  MariaDB user glpi_inv (SELECT on glpi.*, for glpi-inv)',
        '# MARIADB_ROOT_PASSWORD MariaDB root, 127.0.0.1:3306',
        ''
    )
    foreach ($k in ($h.Keys | Sort-Object)) { $lines += "$k=$($h[$k])" }
    Write-Utf8 (Join-Path $Data 'credentials.txt') (($lines -join "`r`n") + "`r`n")
}

# icacls by SID where a well-known one exists: group NAMES are localised.
function Set-Acl-Base([string] $dir) {
    Exec icacls.exe @($dir, '/inheritance:r', '/grant:r', '*S-1-5-18:(OI)(CI)F', '*S-1-5-32-544:(OI)(CI)F') | Out-Null
}
function Grant([string] $dir, [string] $account, [string] $rights) {
    Exec icacls.exe @($dir, '/grant', "${account}:(OI)(CI)$rights") | Out-Null
}

# ------------------------------------------------------------- the programs

function Get-Component([string] $name) { $Manifest.components | Where-Object { $_.name -eq $name } }

function Install-Component($c) {
    $dest = Join-Path $Prog $c.name
    $stamp = Join-Path $dest '.version'
    if ((Test-Path $stamp) -and ((Get-Content $stamp -Raw).Trim() -eq "$($c.version) $($c.sha256)")) {
        Log "$($c.name) $($c.version) already present"
        return
    }
    $tmp = Join-Path $env:TEMP "glpi-server-$($c.name)-$PID"
    if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        $file = Join-Path $tmp ([IO.Path]::GetFileName(([Uri]$c.urls[0]).AbsolutePath))
        $got = $false
        foreach ($u in $c.urls) {
            Log "downloading $u"
            & curl.exe -fsSL --retry 3 -o $file $u
            if ($LASTEXITCODE -eq 0) { $got = $true; break }
            Log "  failed (curl $LASTEXITCODE)"
        }
        if (-not $got) { throw "could not download $($c.name) $($c.version)" }
        $hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower()
        if ($hash -ne $c.sha256) { throw "$($c.name): sha256 $hash does not match the pinned $($c.sha256) - refusing it" }
        Log "  sha256 ok"

        $new = "$dest.new"
        if (Test-Path $new) { Remove-Item -Recurse -Force $new }
        New-Item -ItemType Directory $new | Out-Null
        if ($file -like '*.exe') {
            Copy-Item $file $new
        } else {
            Exec tar.exe @('-xf', $file, '-C', $new) | Out-Null
            # mariadb, nginx and glpi unpack into one top folder; php does not
            $top = @(Get-ChildItem -Force $new)
            if ($top.Count -eq 1 -and $top[0].PSIsContainer) {
                Get-ChildItem -Force $top[0].FullName | Move-Item -Destination $new
                Remove-Item $top[0].FullName
            }
        }
        Set-Content -Path (Join-Path $new '.version') -Value "$($c.version) $($c.sha256)" -Encoding ASCII
        if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
        Move-Item $new $dest
        Log "$($c.name) $($c.version) installed in $dest"
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

function Assert-VcRuntime {
    # PHP's vs17 build needs the Visual C++ 2015-2022 runtime, 14.40 or newer.
    $k = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64' -ErrorAction SilentlyContinue
    if ($k -and $k.Installed -eq 1 -and [version]($k.Version.TrimStart('v')) -ge [version]'14.40') {
        Log "Visual C++ runtime $($k.Version) present"
        return
    }
    $exe = Join-Path $env:TEMP "vc_redist.x64-$PID.exe"
    Log 'installing the Visual C++ 2015-2022 runtime (aka.ms/vs/17/release/vc_redist.x64.exe)'
    & curl.exe -fsSL --retry 3 -o $exe 'https://aka.ms/vs/17/release/vc_redist.x64.exe'
    if ($LASTEXITCODE -ne 0) { throw 'could not download the Visual C++ runtime' }
    # Not pinned by hash - Microsoft replaces it in place - so its signature is checked instead.
    $sig = Get-AuthenticodeSignature $exe
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
        throw "vc_redist.x64.exe is not validly signed by Microsoft ($($sig.Status))"
    }
    $p = Start-Process -FilePath $exe -ArgumentList '/install', '/quiet', '/norestart' -Wait -PassThru
    Remove-Item $exe -ErrorAction SilentlyContinue
    if (@(0, 1638, 3010) -notcontains $p.ExitCode) { throw "vc_redist exited $($p.ExitCode)" }
}

function Assert-PortsFree {
    $ports = @($HttpPort, $DbPort) + (0..($PhpWorkers - 1) | ForEach-Object { $PhpBasePort + $_ })
    foreach ($p in $ports) {
        $l = Get-NetTCPConnection -State Listen -LocalPort $p -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($l) {
            $proc = Get-Process -Id $l.OwningProcess -ErrorAction SilentlyContinue
            throw "port $p is already in use by $($proc.Path) (pid $($l.OwningProcess)) - GLPI needs it"
        }
    }
}

# Windows time zone -> IANA, for php.ini's date.timezone (glpi.nix uses the
# system's). Windows PowerShell 5.1 runs on .NET Framework, which has no
# such conversion; the common zones are listed, anything else gets UTC.
function Get-IanaZone {
    $map = @{
        'W. Europe Standard Time' = 'Europe/Amsterdam'; 'Romance Standard Time' = 'Europe/Paris'
        'Central Europe Standard Time' = 'Europe/Budapest'; 'Central European Standard Time' = 'Europe/Warsaw'
        'GMT Standard Time' = 'Europe/London'; 'Greenwich Standard Time' = 'Atlantic/Reykjavik'
        'E. Europe Standard Time' = 'Europe/Chisinau'; 'FLE Standard Time' = 'Europe/Kyiv'; 'GTB Standard Time' = 'Europe/Bucharest'
        'Russian Standard Time' = 'Europe/Moscow'; 'Turkey Standard Time' = 'Europe/Istanbul'
        'Eastern Standard Time' = 'America/New_York'; 'Central Standard Time' = 'America/Chicago'
        'Mountain Standard Time' = 'America/Denver'; 'Pacific Standard Time' = 'America/Los_Angeles'
        'US Mountain Standard Time' = 'America/Phoenix'; 'Alaskan Standard Time' = 'America/Anchorage'
        'Hawaiian Standard Time' = 'Pacific/Honolulu'; 'Atlantic Standard Time' = 'America/Halifax'
        'E. South America Standard Time' = 'America/Sao_Paulo'; 'SA Pacific Standard Time' = 'America/Bogota'
        'India Standard Time' = 'Asia/Kolkata'; 'China Standard Time' = 'Asia/Shanghai'; 'Tokyo Standard Time' = 'Asia/Tokyo'
        'Singapore Standard Time' = 'Asia/Singapore'; 'Arabian Standard Time' = 'Asia/Dubai'; 'Israel Standard Time' = 'Asia/Jerusalem'
        'AUS Eastern Standard Time' = 'Australia/Sydney'; 'New Zealand Standard Time' = 'Pacific/Auckland'
        'South Africa Standard Time' = 'Africa/Johannesburg'; 'UTC' = 'UTC'
    }
    $id = [TimeZoneInfo]::Local.Id
    if ($map.ContainsKey($id)) { return $map[$id] }
    return 'UTC'
}

# ---------------------------------------------------------------- configure

function Write-PhpIni {
    $php = Join-Path $Prog 'php'
    $tz = Get-IanaZone
    $ini = @"
; Written by glpi-server.ps1 on every install - edits here are overwritten.
; Mirrors the php.ini glpi.nix builds for GLPI.
extension_dir = "$php\ext"
extension = bz2
extension = curl
extension = exif
extension = fileinfo
extension = gd
extension = intl
extension = ldap
extension = mbstring
extension = mysqli
extension = openssl
extension = sodium
extension = zip
zend_extension = opcache

memory_limit = 256M
upload_max_filesize = 100M
post_max_size = 100M
max_execution_time = 600
date.timezone = "$tz"

opcache.enable = 1
opcache.enable_cli = 0
cgi.fix_pathinfo = 0
expose_php = Off

session.cookie_httponly = 1
session.cookie_samesite = "Lax"
"@
    Write-Utf8 (Join-Path $php 'php.ini') $ini
    Log "php.ini written (date.timezone $tz)"
}

function Write-Downstream {
    # GLPI reads inc/downstream.php before anything else
    # (src/Glpi/Application/SystemConfigurator.php) - the hook meant for
    # packagers. It moves every writable path out of the program folder, as
    # glpi.nix does with environment variables.
    $d = $Data.Replace('\', '/')
    $php = @"
<?php
// Written by glpi-server.ps1 (glpi-inv's MSI): GLPI's writable data lives in
// %ProgramData%\GLPI, not in this program folder, which upgrades replace.
define('GLPI_CONFIG_DIR', '$d/config');
define('GLPI_VAR_DIR', '$d/files');
define('GLPI_MARKETPLACE_DIR', '$d/marketplace');
"@
    Write-Utf8 (Join-Path $Prog 'glpi\inc\downstream.php') $php
}

function Write-MariaDbIni {
    $f = Join-Path $Data 'mariadb\my.ini'
    $d = (Join-Path $Data 'mariadb').Replace('\', '/')
    $ini = @"
# Written by glpi-server.ps1. MariaDB for GLPI only: loopback, never the network.
[mysqld]
datadir=$d
port=$DbPort
bind-address=127.0.0.1
character-set-server=utf8mb4
collation-server=utf8mb4_unicode_ci
innodb_buffer_pool_size=256M
[client]
port=$DbPort
plugin-dir=$((Join-Path $Prog 'mariadb\lib\plugin').Replace('\', '/'))
"@
    Write-Utf8 $f $ini
}

function Write-NginxConf {
    $conf = Join-Path $Data 'nginx\conf'
    foreach ($f in 'mime.types', 'fastcgi_params') { Copy-Item (Join-Path $Prog "nginx\conf\$f") $conf -Force }
    $root = (Join-Path $Prog 'glpi\public').Replace('\', '/')
    $upstream = (0..($PhpWorkers - 1) | ForEach-Object { "        server 127.0.0.1:$($PhpBasePort + $_);" }) -join "`r`n"
    $text = @"
# Written by glpi-server.ps1 on every install - edits here are overwritten.
# The same site as glpi.nix's services.nginx.virtualHosts.glpi.
worker_processes 1;
error_log logs/error.log;
pid logs/nginx.pid;

events { worker_connections 512; }

http {
    include mime.types;
    default_type application/octet-stream;
    sendfile on;
    keepalive_timeout 65;
    client_max_body_size 100M;
    gzip on;
    access_log logs/access.log;

    # php-pool.ps1's php-cgi processes, one request each at a time
    upstream php {
$upstream
    }

    server {
        listen 127.0.0.1:$HttpPort;
        listen [::1]:$HttpPort;
        server_name localhost;
        root "$root";

        location / {
            try_files `$uri /index.php`$is_args`$args;
            index index.php;
        }

        location ~ ^/index\.php$ {
            fastcgi_pass php;
            fastcgi_split_path_info ^(.+\.php)(/.*)$;
            include fastcgi_params;
            fastcgi_param SCRIPT_FILENAME `$document_root`$fastcgi_script_name;
            fastcgi_param DOCUMENT_ROOT `$document_root;
            fastcgi_param PATH_INFO `$fastcgi_path_info;
            fastcgi_read_timeout 600;
        }

        location = /nginx_status {
            stub_status;
            allow 127.0.0.1;
            deny all;
        }
    }
}
"@
    Write-Utf8 (Join-Path $conf 'nginx.conf') $text
}

function Write-WinSwService([string] $id, [string] $name, [string] $desc, [string] $exe, [string] $arguments, [string[]] $depends, [string] $stopExe = '', [string] $stopArgs = '') {
    $svcDir = Join-Path $Prog 'services'
    New-Item -ItemType Directory -Force $svcDir | Out-Null
    Copy-Item (Join-Path $Prog 'winsw\WinSW-x64.exe') (Join-Path $svcDir "$id.exe") -Force
    $esc = { param($s) [Security.SecurityElement]::Escape($s) }
    $x = "<service>`r`n  <id>$id</id>`r`n  <name>$(& $esc $name)</name>`r`n  <description>$(& $esc $desc)</description>`r`n"
    $x += "  <executable>$(& $esc $exe)</executable>`r`n  <arguments>$(& $esc $arguments)</arguments>`r`n"
    if ($stopExe) { $x += "  <stopexecutable>$(& $esc $stopExe)</stopexecutable>`r`n  <stoparguments>$(& $esc $stopArgs)</stoparguments>`r`n" }
    foreach ($d in $depends) { $x += "  <depend>$d</depend>`r`n" }
    $x += "  <startmode>Automatic</startmode>`r`n  <onfailure action=`"restart`" delay=`"10 sec`" />`r`n"
    $x += "  <logpath>$(& $esc (Join-Path $Data 'logs'))</logpath>`r`n  <log mode=`"roll-by-size`"><sizeThreshold>10240</sizeThreshold><keepFiles>5</keepFiles></log>`r`n"
    $x += "</service>`r`n"
    Write-Utf8 (Join-Path $svcDir "$id.xml") $x
    Exec (Join-Path $svcDir "$id.exe") @('install') | Out-Null
}

function Set-VirtualAccount([string] $svc, [string] $display) {
    Exec sc.exe @('config', $svc, 'obj=', "NT SERVICE\$svc", 'start=', 'auto', 'DisplayName=', $display) | Out-Null
    Exec sc.exe @('failure', $svc, 'reset=', '86400', 'actions=', 'restart/10000/restart/10000/restart/60000') | Out-Null
    # List access on %ProgramData%\GLPI ITSELF - no (OI)(CI), so not on what
    # is in it: credentials.txt stays SYSTEM/Administrators only. Needed
    # because nginx (ngx_win32_check_filename: GetLongPathNameW) and PHP
    # (its realpath) look up every folder of a path: without it nginx failed
    # with 'CreateFile() "...\nginx\conf\nginx.conf" failed (5: Access is
    # denied)' although that file's own ACL allowed it.
    Exec icacls.exe @($Data, '/grant', "NT SERVICE\${svc}:(RX)") | Out-Null
}

# Run GLPI's console as SYSTEM. Its files land in %ProgramData%\GLPI and
# inherit the ACL that lets glpi-php modify them.
function Glpi([string[]] $argList, [string[]] $Secret = @(), [int[]] $OkCodes = @(0)) {
    $php = Join-Path $Prog 'php\php.exe'
    $console = Join-Path $Prog 'glpi\bin\console'
    return Exec $php (@('-c', (Join-Path $Prog 'php\php.ini'), $console) + $argList + @('--no-interaction', '--no-ansi')) -Secret $Secret -OkCodes $OkCodes
}

function Invoke-Sql([string] $sql, [string] $rootPw, [string[]] $Secret = @()) {
    $cnf = Join-Path $Data "mariadb-root-$PID.cnf"
    Write-Utf8 $cnf "[client]`r`nuser=root`r`npassword=$rootPw`r`nhost=127.0.0.1`r`nport=$DbPort`r`n"
    try {
        return Exec (Join-Path $Prog 'mariadb\bin\mariadb.exe') @("--defaults-extra-file=$cnf", '--batch', '--skip-column-names', '-e', $sql) -Secret (@($rootPw) + $Secret)
    } finally { Remove-Item $cnf -ErrorAction SilentlyContinue }
}

# The GLPI profile glpi-inv logs in with. GLPI has none that fits: in 12.0.1
# only Super-Admin may read inventory agents (right "agent"), so the built-in
# Read-Only profile gets 403 ERROR_RIGHT_MISSING. This is docs/gl-rights.md's
# "Minimum viable service account": a central-interface profile with READ on
# agent, entity, computer, profile and user - and nothing else. Built as a
# copy of Read-Only (id 8, for its interface and settings) with every right
# 0, then those five READ. Idempotent: runs on every install, so it also
# fixes an install that granted Read-Only.
function Set-GlpiInvProfile($cred) {
    $name = 'glpi-inv (read-only)'
    $out = Invoke-Sql (@(
        'USE glpi;',
        "SET @n := '$name';",
        'CREATE TEMPORARY TABLE t AS SELECT * FROM glpi_profiles WHERE id = 8 AND NOT EXISTS (SELECT 1 FROM glpi_profiles WHERE name = @n);',
        "UPDATE t SET id = 0, name = @n, is_default = 0, comment = 'Created by the glpi-inv installer: read access for the glpi-inv dashboard (docs/gl-rights.md).';",
        'INSERT INTO glpi_profiles SELECT * FROM t;',
        'SET @p := (SELECT id FROM glpi_profiles WHERE name = @n);',
        'INSERT INTO glpi_profilerights (profiles_id, name, rights) SELECT @p, r.name, 0 FROM glpi_profilerights r WHERE r.profiles_id = 8 AND NOT EXISTS (SELECT 1 FROM glpi_profilerights x WHERE x.profiles_id = @p AND x.name = r.name);',
        'UPDATE glpi_profilerights SET rights = 0 WHERE profiles_id = @p;',
        "UPDATE glpi_profilerights SET rights = 1 WHERE profiles_id = @p AND name IN ('agent', 'entity', 'computer', 'profile', 'user');",
        'SELECT @p;'
    ) -join ' ') $cred.MARIADB_ROOT_PASSWORD
    $id = ("$out".Trim() -split '\s+')[-1]
    if ($id -notmatch '^\d+$') { throw "could not create the GLPI profile '$name' (got '$out')" }

    $has = Invoke-Sql "SELECT COUNT(*) FROM glpi.glpi_profiles_users pu JOIN glpi.glpi_users u ON u.id = pu.users_id WHERE u.name = 'glpi-inv' AND pu.profiles_id = $id AND pu.entities_id = 0;" $cred.MARIADB_ROOT_PASSWORD
    if ("$has".Trim() -eq '0') {
        Glpi @('user:grant', 'glpi-inv', "--profile=$id", '--entity=0', '--recursive') | Out-Null
    }
    # one profile only: drop what earlier installs granted (Read-Only), and
    # make this the default so GLPI opens API sessions with it
    # (USE: MariaDB wants a default database for a multi-table DELETE)
    Invoke-Sql "USE glpi; DELETE pu FROM glpi_profiles_users pu JOIN glpi_users u ON u.id = pu.users_id WHERE u.name = 'glpi-inv' AND pu.profiles_id <> $id; UPDATE glpi_users SET profiles_id = $id WHERE name = 'glpi-inv';" $cred.MARIADB_ROOT_PASSWORD | Out-Null
    Log "glpi-inv's GLPI account has profile '$name' (id $id): READ on agent, entity, computer, profile, user"
}

# Fill glpi-inv's env file with the local GLPI - but only the lines still
# empty or commented out: an admin's own values always win. If GLPI_URL
# already points somewhere else, nothing is touched.
function Update-GlpiInvEnv($cred) {
    if (-not (Test-Path $GlpiInvEnv)) { Log "no $GlpiInvEnv (glpi-inv's secure-config creates it) - skipped"; return }
    $text = [IO.File]::ReadAllText($GlpiInvEnv)
    if ($text -match '(?m)^GLPI_URL=(.+?)\r?$' -and $Matches[1].Trim() -notmatch '^http://(localhost|127\.0\.0\.1):8080/?$') {
        Log "glpi-inv's env points at $($Matches[1].Trim()) - left alone"
        return
    }
    $want = [ordered]@{
        GLPI_URL           = "http://127.0.0.1:$HttpPort"
        GLPI_CLIENT_ID     = $cred.GLPI_INV_CLIENT_ID
        GLPI_CLIENT_SECRET = $cred.GLPI_INV_CLIENT_SECRET
        GLPI_USERNAME      = $cred.GLPI_INV_USER
        GLPI_PASSWORD      = $cred.GLPI_INV_USER_PASSWORD
        GLPI_DB_URL        = "mysql://glpi_inv:$($cred.GLPI_INV_DB_PASSWORD)@127.0.0.1:$DbPort/glpi"
    }
    $changed = @(); $kept = @()
    foreach ($k in $want.Keys) {
        $v = $want[$k]
        $empty = "(?m)^$k=[ \t]*(?=\r?$)"
        $commented = "(?m)^#[ \t]*$k=.*?(?=\r?$)"
        if ($text -match $empty) { $text = ([regex]$empty).Replace($text, "$k=$v", 1); $changed += $k }
        elseif ($text -notmatch "(?m)^$k=" -and $text -match $commented) { $text = ([regex]$commented).Replace($text, "$k=$v", 1); $changed += $k }
        elseif ($text -match "(?m)^$k=") { $kept += $k }
    }
    if ($kept) { Log "glpi-inv env: kept the values already set for $($kept -join ', ') - the local GLPI's are in $Data\credentials.txt" }
    if ($changed) {
        Write-Utf8 $GlpiInvEnv $text   # in place: the file keeps its ACL
        Log "glpi-inv env: set $($changed -join ', ')"
    } else { Log 'glpi-inv env: already configured' }
}

# ------------------------------------------------------------------ actions

# install runs in twelve small steps ($Steps, in order), which the MSI calls
# as twelve custom actions so that each gets its own status line under the
# progress bar (ProgressText in glpi-inv.wxs) - a custom action run through
# WixQuietExec cannot report progress itself, so the steps ARE the progress.
# Each step reads what the earlier ones left on disk (credentials.txt, the
# programs), so they can also be run one by one.
$Steps = @('prepare', 'php', 'mariadb', 'nginx', 'winsw', 'glpi',
           'database', 'schema', 'accounts', 'php-service', 'web', 'connect')

function Start-Step([string] $name) {
    $script:LogFile = Join-Path $Data 'logs\setup.log'
    Log "=== glpi-server install, step $name (script in $Here)"
}

# stop what runs, check ports and the C++ runtime
function Step-Prepare {
    $fresh = -not (Test-Path $Data)
    foreach ($d in @($Data, (Join-Path $Data 'logs'))) { New-Item -ItemType Directory -Force $d | Out-Null }
    if ($fresh) { Set-Content -Path $FreshMarker -Value 'removed when the install succeeds' }
    Start-Step 'prepare'

    Stop-OurServices
    Remove-OurServices
    Assert-PortsFree
    Assert-VcRuntime
}

# one program: download, check, unpack (php, mariadb, nginx, winsw, glpi)
function Step-Download([string] $name) {
    Start-Step $name
    Install-Component (Get-Component $name)
}

# data folders, ACLs, passwords, MariaDB running with its two users
function Step-Database {
    Start-Step 'database'
    # data folders, then the base ACL: SYSTEM and Administrators only
    foreach ($d in 'mariadb', 'config', 'files', 'marketplace', 'nginx\conf', 'nginx\logs', 'nginx\temp') {
        New-Item -ItemType Directory -Force (Join-Path $Data $d) | Out-Null
    }
    Set-Acl-Base $Data
    Exec icacls.exe @("$Data\*", '/reset', '/T', '/C', '/Q') | Out-Null

    $cred = Read-Credentials
    foreach ($k in 'MARIADB_ROOT_PASSWORD', 'GLPI_DB_PASSWORD', 'GLPI_INV_DB_PASSWORD') { if (-not $cred[$k]) { $cred[$k] = New-Password } }
    Save-Credentials $cred

    # --- MariaDB
    Write-PhpIni
    Write-Downstream
    $dbDir = Join-Path $Data 'mariadb'
    if (-not (Test-Path (Join-Path $dbDir 'mysql'))) {
        Log 'initialising the MariaDB data directory'
        # mariadb-install-db refuses a non-empty datadir; my.ini goes in after
        Get-ChildItem -Force $dbDir | Remove-Item -Recurse -Force
        Exec (Join-Path $Prog 'mariadb\bin\mariadb-install-db.exe') @("--datadir=$dbDir", "--password=$($cred.MARIADB_ROOT_PASSWORD)", "--port=$DbPort") -Secret @($cred.MARIADB_ROOT_PASSWORD) | Out-Null
    }
    Write-MariaDbIni
    Exec (Join-Path $Prog 'mariadb\bin\mysqld.exe') @('--install', 'glpi-mariadb', "--defaults-file=$dbDir\my.ini") | Out-Null
    Set-VirtualAccount 'glpi-mariadb' 'GLPI MariaDB'
    Grant $dbDir 'NT SERVICE\glpi-mariadb' 'M'
    Grant (Join-Path $Data 'logs') 'NT SERVICE\glpi-mariadb' 'M'
    Start-Service glpi-mariadb
    Wait-Port $DbPort 60
    Log 'MariaDB running'

    $g = $cred.GLPI_DB_PASSWORD; $i = $cred.GLPI_INV_DB_PASSWORD
    Invoke-Sql (@(
        'CREATE DATABASE IF NOT EXISTS glpi CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;',
        "CREATE USER IF NOT EXISTS 'glpi'@'localhost' IDENTIFIED BY '$g';",
        "ALTER USER 'glpi'@'localhost' IDENTIFIED BY '$g';",
        "GRANT ALL PRIVILEGES ON glpi.* TO 'glpi'@'localhost';",
        "GRANT SELECT ON mysql.time_zone_name TO 'glpi'@'localhost';",
        "CREATE USER IF NOT EXISTS 'glpi_inv'@'localhost' IDENTIFIED BY '$i';",
        "ALTER USER 'glpi_inv'@'localhost' IDENTIFIED BY '$i';",
        "GRANT SELECT ON glpi.* TO 'glpi_inv'@'localhost';",
        'FLUSH PRIVILEGES;'
    ) -join ' ') $cred.MARIADB_ROOT_PASSWORD -Secret @($g, $i)
    # glpi-inv's own error message would otherwise be its only clue
    Log 'database glpi and users glpi, glpi_inv ready'

    # Time zone tables, for GLPI's timezones feature (enabled in the schema
    # step). Windows has no zoneinfo for mariadb-tzinfo-to-sql; tz-to-sql.php
    # writes the same rows from PHP's own time zone database. Once: only
    # while the tables are empty.
    $n = Invoke-Sql 'SELECT COUNT(*) FROM mysql.time_zone_name;' $cred.MARIADB_ROOT_PASSWORD
    if ("$n".Trim() -eq '0') {
        $sql = Join-Path $Data "tz-$PID.sql"
        try {
            # Start-Process, not ">": Windows PowerShell would write UTF-16
            $p = Start-Process -FilePath (Join-Path $Prog 'php\php.exe') -NoNewWindow -Wait -PassThru -RedirectStandardOutput $sql `
                -ArgumentList '-c', "`"$(Join-Path $Prog 'php\php.ini')`"", "`"$(Join-Path $Here 'tz-to-sql.php')`""
            if ($p.ExitCode -ne 0) { throw "tz-to-sql.php exited $($p.ExitCode)" }
            Invoke-Sql "USE mysql; source $($sql.Replace('\', '/'));" $cred.MARIADB_ROOT_PASSWORD | Out-Null
        } finally { Remove-Item $sql -ErrorAction SilentlyContinue }
        $n = Invoke-Sql 'SELECT COUNT(*) FROM mysql.time_zone_name;' $cred.MARIADB_ROOT_PASSWORD
        Log "time zone tables loaded: $("$n".Trim()) zones"
    }
}

# GLPI's tables: install once, update after
function Step-Schema {
    Start-Step 'schema'
    $cred = Read-Credentials
    $g = $cred.GLPI_DB_PASSWORD
    $configDb = Join-Path $Data 'config\config_db.php'
    if (-not (Test-Path $configDb)) {
        Log 'installing the GLPI database (database:install)'
        Glpi @('database:install', '--db-host=127.0.0.1', "--db-port=$DbPort", '--db-name=glpi', '--db-user=glpi', "--db-password=$g", '--default-language=en_GB') -Secret @($g) | Out-Null
    } else {
        Log 'GLPI database exists - database:update'
        Glpi @('database:update') | Out-Null
    }
    # Needs the time zone tables (database step); safe to repeat. Not fatal:
    # GLPI works without it, only per-user time zones are missing.
    $out = Glpi @('database:enable_timezones') -OkCodes @(0, 1, 2, 3, 4)
    if ("$out" -notmatch 'has been enabled') { Log "WARNING: GLPI time zones not enabled - see the lines above" }
}

# API settings; accounts and the OAuth client, once
function Step-Accounts {
    Start-Step 'accounts'
    $cred = Read-Credentials
    $g = $cred.GLPI_DB_PASSWORD
    foreach ($kv in @(@('enable_api', '1'), @('enable_hlapi', '1'), @('enable_api_login_credentials', '1'),
                      @('url_base', "http://localhost:$HttpPort"), @('url_base_api', "http://localhost:$HttpPort/api.php"))) {
        Glpi @('config:set', $kv[0], $kv[1]) | Out-Null
    }

    # --- accounts and the OAuth client, once
    if (-not $cred.GLPI_INV_CLIENT_ID) {
        # GLPI ships four accounts with published passwords (glpi.nix says so too)
        $cred.GLPI_ADMIN_PASSWORD = New-Password
        Glpi @('user:reset_password', 'glpi', "--password=$($cred.GLPI_ADMIN_PASSWORD)") -Secret @($cred.GLPI_ADMIN_PASSWORD) | Out-Null
        foreach ($u in 'tech', 'normal', 'post-only') { Glpi @('user:disable', $u) | Out-Null }
        $cred.GLPI_INV_USER = 'glpi-inv'
        $cred.GLPI_INV_USER_PASSWORD = New-Password
        Glpi @('user:create', 'glpi-inv', "--password=$($cred.GLPI_INV_USER_PASSWORD)") -Secret @($cred.GLPI_INV_USER_PASSWORD) | Out-Null
        $env:GLPI_SETUP_DB_PASSWORD = $g
        try {
            $out = Exec (Join-Path $Prog 'php\php.exe') @('-c', (Join-Path $Prog 'php\php.ini'), (Join-Path $Here 'new-oauth-client.php'), (Join-Path $Data 'config')) -Secret @($g) -Quiet
        } finally { Remove-Item Env:\GLPI_SETUP_DB_PASSWORD }
        $idSecret = ("$out".Trim()) -split '\s+'
        $cred.GLPI_INV_CLIENT_ID = $idSecret[0]; $cred.GLPI_INV_CLIENT_SECRET = $idSecret[1]
        Save-Credentials $cred
        Log 'GLPI accounts set: glpi (new password), glpi-inv created; tech, normal, post-only disabled; OAuth client glpi-inv created'
    }
    Set-GlpiInvProfile $cred

}

# the php-cgi pool as a service
function Step-PhpService {
    Start-Step 'php-service'
    $ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    Write-WinSwService 'glpi-php' 'GLPI PHP' 'php-cgi for GLPI (glpi-inv installer) and GLPI''s cron' $ps `
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$Here\php-pool.ps1`" -PhpDir `"$Prog\php`" -GlpiDir `"$Prog\glpi`" -Workers $PhpWorkers -BasePort $PhpBasePort" @('glpi-mariadb')
    Set-VirtualAccount 'glpi-php' 'GLPI PHP'
    foreach ($d in 'config', 'files', 'marketplace', 'logs') { Grant (Join-Path $Data $d) 'NT SERVICE\glpi-php' 'M' }
    Start-Service glpi-php
    try { Wait-Port $PhpBasePort 60 } catch {
        $f = Join-Path $Data 'logs\glpi-php.err.log'
        if (Test-Path $f) { Log "last lines of ${f}:"; Get-Content $f -Tail 5 | ForEach-Object { Log "  $_" } }
        throw
    }
    Log 'PHP running'
}

# nginx as a service; GLPI must answer
function Step-Web {
    Start-Step 'web'
    Write-NginxConf
    $prefix = (Join-Path $Data 'nginx').Replace('\', '/') + '/'
    $nginx = Join-Path $Prog 'nginx\nginx.exe'
    Write-WinSwService 'glpi-nginx' 'GLPI nginx' 'nginx serving GLPI on localhost:8080 (glpi-inv installer)' $nginx `
        "-p $prefix -c conf/nginx.conf" @('glpi-php') $nginx "-p $prefix -c conf/nginx.conf -s quit"
    Set-VirtualAccount 'glpi-nginx' 'GLPI nginx'
    Grant (Join-Path $Data 'nginx') 'NT SERVICE\glpi-nginx' 'M'
    Grant (Join-Path $Data 'logs') 'NT SERVICE\glpi-nginx' 'M'

    Start-Service glpi-nginx
    try { Wait-Port $HttpPort 60 } catch {
        # say WHY in the log the MSI keeps, not only that it did not start
        foreach ($f in (Join-Path $Data 'nginx\logs\error.log'), (Join-Path $Data 'logs\glpi-php.err.log')) {
            if (Test-Path $f) { Log "last lines of ${f}:"; Get-Content $f -Tail 5 | ForEach-Object { Log "  $_" } }
        }
        throw
    }
    $code = & curl.exe -s -o NUL -w '%{http_code}' "http://127.0.0.1:$HttpPort/"
    Log "GLPI answers HTTP $code at http://localhost:$HttpPort/"
    if ($code -notmatch '^(200|302)$') { throw "GLPI answered HTTP $code - see $Data\logs and $Data\nginx\logs" }
}

# fill glpi-inv's env; the install counts as done from here
function Step-Connect {
    Start-Step 'connect'
    Update-GlpiInvEnv (Read-Credentials)
    Remove-Item $FreshMarker -ErrorAction SilentlyContinue
    Log "=== done. GLPI: http://localhost:$HttpPort/ - login glpi, password in $Data\credentials.txt"
}

function Do-Uninstall([bool] $alsoFreshData) {
    if (Test-Path (Join-Path $Data 'logs')) { $script:LogFile = Join-Path $Data 'logs\setup.log' }
    Log "=== glpi-server $Action"
    Stop-OurServices
    Remove-OurServices
    if (Test-Path $Prog) {
        Remove-Item -Recurse -Force $Prog -ErrorAction SilentlyContinue
        if (Test-Path $Prog) { Log "could not remove all of $Prog (a file in use?)" } else { Log "removed $Prog" }
    }
    if ($alsoFreshData -and (Test-Path $FreshMarker)) {
        $script:LogFile = $null
        Remove-Item -Recurse -Force $Data -ErrorAction SilentlyContinue
        Log "removed $Data (created by the install being rolled back)"
    } elseif (Test-Path $Data) {
        Log "kept $Data - the database, GLPI's files and credentials.txt. Delete it by hand to drop them."
    }
}

try {
    switch ($Action) {
        'install' {
            foreach ($s in $(if ($Step -eq 'all') { $Steps } else { @($Step) })) {
                switch ($s) {
                    'prepare' { Step-Prepare }
                    { $_ -in 'php', 'mariadb', 'nginx', 'winsw', 'glpi' } { Step-Download $s }
                    'database' { Step-Database }
                    'schema' { Step-Schema }
                    'accounts' { Step-Accounts }
                    'php-service' { Step-PhpService }
                    'web' { Step-Web }
                    'connect' { Step-Connect }
                }
            }
        }
        'uninstall' { Do-Uninstall $false }
        'rollback' { Do-Uninstall $true }
    }
    exit 0
} catch {
    Log "FAILED: $($_.Exception.Message)"
    Log "  at $($_.InvocationInfo.PositionMessage -replace '\r?\n', ' ')"
    exit 1
}
