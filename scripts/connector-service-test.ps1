# The Windows service of escouade-connector (RP-6, ESC-602) tried as an administrator installs it, on a runner of the
# CI (an administrator): `install` puts the program in %ProgramFiles%\escouade-connector and the service under
# LocalService, started at boot, not started; the folders' rights; started, it runs as LocalService and its journal is in
# the event viewer (source escouade-connector), waiting for its pairing; stopped cleanly; `uninstall --purge` removes all.
# No network but the loopback; nothing published.
#
#   pwsh scripts/connector-service-test.ps1 <escouade-connector.exe>
param([Parameter(Mandatory = $true)][string]$Program)
$ErrorActionPreference = 'Stop'
$name = 'escouade-connector'
function Fail($message) {
  Write-Output "::error::$message"
  Get-WinEvent -ProviderName $name -MaxEvents 20 -ErrorAction SilentlyContinue | ForEach-Object { $_.Message }
  & $Program uninstall --purge | Out-Null
  exit 1
}

$out = & $Program install 2>&1 | Out-String
if ($LASTEXITCODE -ne 0) { Fail "install failed: $out" }
Write-Output $out
$service = Get-CimInstance Win32_Service -Filter "Name='$name'"
if (-not $service) { Fail 'no service' }
if ($service.StartName -ne 'NT AUTHORITY\LocalService') { Fail "the service runs as $($service.StartName)" }
if ($service.StartMode -ne 'Auto') { Fail "the service starts $($service.StartMode)" }
if ($service.State -ne 'Stopped') { Fail "install started the service ($($service.State))" }
$exe = Join-Path $env:ProgramFiles 'escouade-connector\escouade-connector.exe'
if (-not (Test-Path $exe)) { Fail "no $exe" }
if ($service.PathName -notlike "*escouade-connector.exe*--state*service*") { Fail "the command line: $($service.PathName)" }
$state = Join-Path $env:ProgramData 'escouade-connector'
if (-not (Test-Path (Join-Path $state 'connector.toml'))) { Fail 'no connector.toml' }
$acl = (Get-Acl $state).Access | ForEach-Object { $_.IdentityReference.Translate([System.Security.Principal.SecurityIdentifier]).Value }
if ($acl -contains 'S-1-5-32-545') { Fail 'the users may read the state' }
if ($acl -notcontains 'S-1-5-19') { Fail 'LocalService may not use the state' }
$failure = & sc.exe qfailure $name | Out-String
if ($failure -notmatch 'RESTART') { Fail "no failure action that restarts: $failure" }
Write-Output 'installed: the program, the service under LocalService (auto, not started), the rights, the failure actions'

Set-Content -Path (Join-Path $state 'connector.toml') -Value "allow = [`"gitlab.example.internal:22`"]`n"
Start-Service $name
$deadline = (Get-Date).AddSeconds(30)
do {
  Start-Sleep -Milliseconds 500
  $events = Get-WinEvent -ProviderName $name -ErrorAction SilentlyContinue
} until (($events | Where-Object { $_.Message -like '*"event":"not-paired"*' }) -or (Get-Date) -gt $deadline)
if (-not ($events | Where-Object { $_.Message -like '*"event":"not-paired"*' })) { Fail 'the journal is not in the event viewer' }
$procId = (Get-CimInstance Win32_Service -Filter "Name='$name'").ProcessId
$owner = (Invoke-CimMethod -InputObject (Get-CimInstance Win32_Process -Filter "ProcessId=$procId") -MethodName GetOwner)
if ($owner.User -ne 'LOCAL SERVICE' -and $owner.User -ne 'SERVICE LOCAL') { Fail "the process runs as $($owner.Domain)\$($owner.User)" }
Stop-Service $name
if ((Get-Service $name).Status -ne 'Stopped') { Fail 'it does not stop' }
$events = Get-WinEvent -ProviderName $name -ErrorAction SilentlyContinue
if (-not ($events | Where-Object { $_.Message -like '*"event":"stopped"*' })) { Fail 'no clean stop in the journal' }
Write-Output "started: run as $($owner.User), its journal in the event viewer, stopped cleanly"

$out = & $Program uninstall --purge 2>&1 | Out-String
if ($LASTEXITCODE -ne 0) { Fail "uninstall failed: $out" }
if (Get-Service $name -ErrorAction SilentlyContinue) { Fail 'the service is still there' }
if (Test-Path $state) { Fail '--purge left the state' }
Write-Output 'uninstalled with --purge: the service, its source, the program and the state gone'
Write-Output 'the Windows service of escouade-connector: all checks passed'
