# Holds the settings and the state of a data folder as another program may (ESC-915), to see by hand what the start does:
#   pwsh scripts/held-demo.ps1 -Dir <folder> [-Seconds 60]
# then start the app with ESCOUADE_DATA_DIR=<folder>. Under a second and a half, it starts on them; past it, it says so and
# « Réessayer » starts once they are let go. The folder is made with one project, its autopilot off: never give it your own.
param([Parameter(Mandatory)][string]$Dir, [int]$Seconds = 60)
$ErrorActionPreference = 'Stop'
$Dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Dir)
if ($Dir.TrimEnd('\') -eq (Join-Path $HOME '.escouade')) { throw 'a folder of its own, not ~/.escouade' }
New-Item -ItemType Directory -Force $Dir | Out-Null
$settings = Join-Path $Dir 'settings.json'
$state = Join-Path $Dir 'state.json'
if (-not (Test-Path $settings)) {
  '{"telemetry":false,"nameAsked":true,"agentMode":"auto","language":"fr"}' | Set-Content -NoNewline $settings
}
if (-not (Test-Path $state)) {
  $project = @{ id = 'demo915'; name = 'escouade'; path = (Split-Path $PSScriptRoot); color = 'oklch(0.72 0.12 48)'; board = @{ autopilot = $false } }
  @{ projects = @($project); ui = @{ activeProject = 'demo915'; view = 'project'; selectedAgent = @{} } } | ConvertTo-Json -Depth 5 | Set-Content -NoNewline $state
}
$held = @($settings, $state) | ForEach-Object { [IO.File]::Open($_, 'Open', 'Read', 'None') }
"$Dir : settings.json and state.json held for $Seconds s"
Start-Sleep $Seconds
$held | ForEach-Object { $_.Dispose() }
'let go'
