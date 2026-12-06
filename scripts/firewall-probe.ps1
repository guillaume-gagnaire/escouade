<#
.SYNOPSIS
  Relève les sockets d'écoute (TCP) et les sockets liées (UDP) des programmes de dev et de test d'Escouade pendant une
  commande, et échoue sur toute adresse locale qui n'est pas la boucle locale (ESC-77).

.DESCRIPTION
  Le Pare-feu Windows demande « Autoriser l'accès » pour un programme qui écoute (TCP) ou se lie (UDP) sur une adresse
  autre que la boucle locale (0.0.0.0, ::, une adresse du réseau), et sa règle tient au chemin du programme : chaque
  worktree, chaque cible et chaque hachage de binaire de test en refait une. Ce script lance chaque commande donnée et,
  tant qu'elle tourne, lit toutes les 20 ms les tables TCP (écoute) et UDP du système avec leur processus
  (GetExtendedTcpTable et GetExtendedUdpTable d'IP Helper : ce que lisent Get-NetTCPConnection et Get-NetUDPEndpoint,
  en quelques microsecondes au lieu d'une requête CIM, pour voir aussi une socket de courte vie).

  Un processus compte quand il descend de la commande lancée (pas l'app installée, ni les tests d'un autre worktree qui
  tournent en même temps) et que son exécutable est sous une des racines (-Roots : le worktree et sa cible de build par
  défaut) ou que son nom est node, escouade, escouade-server ou escouade_lib-<hachage>. Rien n'est ajouté au pare-feu
  du poste, et rien n'en est retiré.

.EXAMPLE
  cd src-tauri; pwsh ../scripts/firewall-probe.ps1 -Command 'cargo nextest run --workspace' -Report before.json
  pwsh scripts/firewall-probe.ps1 -Command 'npx playwright test tests/e2e/app.spec.ts tests/e2e/phone.spec.ts'
#>
param(
  # Les commandes à lancer, l'une après l'autre (chacune dans un pwsh enfant, depuis le dossier courant).
  [Parameter(Mandatory = $true)][string[]]$Command,
  # Où écrire le relevé (JSON) ; rien d'écrit sans.
  [string]$Report,
  # Les dossiers dont les programmes comptent ; par défaut le dépôt et sa cible de build (jonction suivie).
  [string[]]$Roots,
  # L'intervalle des relevés, en millisecondes.
  [int]$IntervalMs = 20
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'firewall-probe.ps1 : le Pare-feu Windows ne concerne que Windows.' }

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Net;
using System.Runtime.InteropServices;
using System.Text;

public static class EscouadeSockets {
    [DllImport("iphlpapi.dll")] static extern uint GetExtendedTcpTable(IntPtr t, ref int size, bool order, int af, int cls, int r);
    [DllImport("iphlpapi.dll")] static extern uint GetExtendedUdpTable(IntPtr t, ref int size, bool order, int af, int cls, int r);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr h, int flags, StringBuilder name, ref int size);

    const int AF_INET = 2, AF_INET6 = 23;
    const int TCP_TABLE_OWNER_PID_LISTENER = 3, UDP_TABLE_OWNER_PID = 1;
    static readonly Dictionary<int, string> paths = new Dictionary<int, string>();

    public class Socket { public string Proto; public string Address; public int Port; public int Pid; public string Path; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct PROCESSENTRY32W {
        public int dwSize; public int cntUsage; public int th32ProcessID; public IntPtr th32DefaultHeapID; public int th32ModuleID;
        public int cntThreads; public int th32ParentProcessID; public int pcPriClassBase; public int dwFlags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szExeFile;
    }
    [DllImport("kernel32.dll")] static extern IntPtr CreateToolhelp32Snapshot(int flags, int pid);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32FirstW(IntPtr snap, ref PROCESSENTRY32W e);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool Process32NextW(IntPtr snap, ref PROCESSENTRY32W e);

    // Every process's parent, now (TH32CS_SNAPPROCESS).
    public static Dictionary<int, int> Parents() {
        var parents = new Dictionary<int, int>();
        IntPtr snap = CreateToolhelp32Snapshot(2, 0);
        if (snap == new IntPtr(-1)) return parents;
        try {
            var e = new PROCESSENTRY32W { dwSize = Marshal.SizeOf(typeof(PROCESSENTRY32W)) };
            for (bool ok = Process32FirstW(snap, ref e); ok; ok = Process32NextW(snap, ref e)) parents[e.th32ProcessID] = e.th32ParentProcessID;
        } finally { CloseHandle(snap); }
        return parents;
    }

    // Adds to `ours` every process that descends from one of them; forgets those gone (their pid may be another's next).
    public static void Descendants(HashSet<int> ours) {
        var parents = Parents();
        if (parents.Count == 0) return;
        ours.RemoveWhere(pid => !parents.ContainsKey(pid));
        bool grew = true;
        while (grew) {
            grew = false;
            foreach (var p in parents) if (!ours.Contains(p.Key) && ours.Contains(p.Value)) { ours.Add(p.Key); grew = true; }
        }
    }

    public static string PathOf(int pid) {
        string known;
        if (paths.TryGetValue(pid, out known)) return known;
        string path = "";
        IntPtr h = OpenProcess(0x1000, false, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if (h != IntPtr.Zero) {
            var sb = new StringBuilder(1024); int n = sb.Capacity;
            if (QueryFullProcessImageName(h, 0, sb, ref n)) path = sb.ToString(0, n);
            CloseHandle(h);
        }
        paths[pid] = path;
        return path;
    }

    // A pid seen again later may be another process: forget those no longer in a table.
    public static void Forget(HashSet<int> alive) {
        var gone = new List<int>();
        foreach (var k in paths.Keys) if (!alive.Contains(k)) gone.Add(k);
        foreach (var k in gone) paths.Remove(k);
    }

    static IntPtr Table(bool tcp, int af, out int size) {
        size = 0;
        int cls = tcp ? TCP_TABLE_OWNER_PID_LISTENER : UDP_TABLE_OWNER_PID;
        for (int i = 0; i < 8; i++) {
            IntPtr buf = size > 0 ? Marshal.AllocHGlobal(size) : IntPtr.Zero;
            uint r = tcp ? GetExtendedTcpTable(buf, ref size, false, af, cls, 0) : GetExtendedUdpTable(buf, ref size, false, af, cls, 0);
            if (r == 0) return buf;
            if (buf != IntPtr.Zero) Marshal.FreeHGlobal(buf);
            if (r != 122) return IntPtr.Zero; // ERROR_INSUFFICIENT_BUFFER: once more, bigger
            size += 4096;
        }
        return IntPtr.Zero;
    }

    static int Port(IntPtr p) { int raw = Marshal.ReadInt32(p); return ((raw & 0xff) << 8) | ((raw >> 8) & 0xff); }

    public static List<Socket> Sample() {
        var all = new List<Socket>();
        foreach (bool tcp in new[] { true, false }) {
            foreach (int af in new[] { AF_INET, AF_INET6 }) {
                int size; IntPtr buf = Table(tcp, af, out size);
                if (buf == IntPtr.Zero) continue;
                try {
                    int n = Marshal.ReadInt32(buf);
                    // MIB_TCPROW_OWNER_PID 24, MIB_TCP6ROW_OWNER_PID 56, MIB_UDPROW_OWNER_PID 12, MIB_UDP6ROW_OWNER_PID 28
                    int row = tcp ? (af == AF_INET ? 24 : 56) : (af == AF_INET ? 12 : 28);
                    for (int i = 0; i < n; i++) {
                        IntPtr p = buf + 4 + i * row;
                        IPAddress addr; int port, pid;
                        if (af == AF_INET) {
                            int o = tcp ? 4 : 0;
                            addr = new IPAddress(BitConverter.GetBytes(Marshal.ReadInt32(p + o)));
                            port = Port(p + o + 4);
                            pid = Marshal.ReadInt32(p + row - 4);
                        } else {
                            var b = new byte[16]; Marshal.Copy(p, b, 0, 16);
                            addr = new IPAddress(b);
                            port = Port(p + 20);
                            pid = Marshal.ReadInt32(p + row - 4);
                        }
                        all.Add(new Socket { Proto = tcp ? "TCP" : "UDP", Address = addr.ToString(), Port = port, Pid = pid, Path = PathOf(pid) });
                    }
                } finally { Marshal.FreeHGlobal(buf); }
            }
        }
        return all;
    }
}
'@

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $Roots) {
  $Roots = @($repo)
  $target = Join-Path $repo 'src-tauri/target'
  if (Test-Path $target) {
    $item = Get-Item $target -Force
    if ($item.LinkTarget) { $Roots += [IO.Path]::GetFullPath($item.LinkTarget, (Split-Path $target)) }
  }
}
$Roots = $Roots | ForEach-Object { $_.TrimEnd('\', '/').Replace('/', '\') }
$names = '^(node|escouade|escouade-server|escouade-team-server|escouade-gate|escouade-connector|escouade_lib-[0-9a-f]+)$'

function Test-Ours([string]$path) {
  if (-not $path) { return $false }
  foreach ($r in $Roots) { if ($path.StartsWith($r + '\', [StringComparison]::OrdinalIgnoreCase)) { return $true } }
  return [IO.Path]::GetFileNameWithoutExtension($path) -match $names
}
function Test-Loopback([string]$address) {
  $ip = [Net.IPAddress]::Parse($address)
  return [Net.IPAddress]::IsLoopback($ip)
}

# Only the processes the commands start count, and their descendants: not the user's installed app, nor the tests of
# another worktree running at the same time (their binaries bear the same names).

$seen = @{}
$samples = 0
$results = @()
foreach ($cmd in $Command) {
  Write-Host "firewall-probe : $cmd"
  $started = Get-Date
  $child = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-Command', $cmd) -NoNewWindow -PassThru
  $null = $child.Handle # keeps the exit code readable
  $ours = [Collections.Generic.HashSet[int]]::new()
  $null = $ours.Add($child.Id)
  while ($true) {
    $alive = [Collections.Generic.HashSet[int]]::new()
    $sockets = [EscouadeSockets]::Sample()
    [EscouadeSockets]::Descendants($ours)
    foreach ($s in $sockets) {
      $null = $alive.Add($s.Pid)
      if (-not $ours.Contains($s.Pid)) { continue }
      if (-not (Test-Ours $s.Path)) { continue }
      $key = "$($s.Path)|$($s.Proto)|$($s.Address)|$($s.Port)"
      if (-not $seen.ContainsKey($key)) {
        $seen[$key] = [pscustomobject]@{
          program  = $s.Path
          name     = [IO.Path]::GetFileName($s.Path)
          proto    = $s.Proto
          address  = $s.Address
          port     = $s.Port
          loopback = (Test-Loopback $s.Address)
          command  = $cmd
        }
      }
    }
    [EscouadeSockets]::Forget($alive)
    $samples++
    if ($child.HasExited) { break }
    Start-Sleep -Milliseconds $IntervalMs
  }
  $results += [pscustomobject]@{ command = $cmd; exitCode = $child.ExitCode; seconds = [int]((Get-Date) - $started).TotalSeconds }
}

$all = @($seen.Values)
$outside = @($all | Where-Object { -not $_.loopback })
# A program's rule is per path: the paths that would have asked, and the binds outside the loopback by program name
# (the hash of a test binary left out).
$programs = @($outside | ForEach-Object program | Sort-Object -Unique)
$summary = [ordered]@{
  samples        = $samples
  commands       = $results
  sockets        = $all.Count
  loopback       = @($all | Where-Object loopback).Count
  outside        = $outside.Count
  programsAsking = $programs.Count
  outsideList    = @($outside | Sort-Object name, proto, address, port | Select-Object name, proto, address, port, program, command)
}
if ($Report) { $summary | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $Report }

Write-Host ''
Write-Host "Relevés : $samples ; sockets vues : $($all.Count) (boucle locale : $($summary.loopback), hors boucle locale : $($outside.Count)) ; programmes qui demanderaient le pare-feu : $($programs.Count)"
foreach ($o in $summary.outsideList) { Write-Host ("  {0,-4} {1,-40} {2}  ({3})" -f $o.proto, "$($o.address):$($o.port)", $o.name, $o.program) }
foreach ($r in $results) { Write-Host "  sortie $($r.exitCode) en $($r.seconds) s : $($r.command)" }

if ($outside.Count -gt 0) { exit 1 }
if ($results | Where-Object { $_.exitCode -ne 0 }) { exit 2 }
exit 0
