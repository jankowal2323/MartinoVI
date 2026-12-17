<#
.SYNOPSIS
Starts the title with a Legion Go profile and logs every frame to a CSV
(LARP_FRAMETIME_LOG), for before/after measurements on the handheld.
.EXAMPLE
.\scripts\legion-go-run.ps1 -Game 'E:\Games\Title\game_scarlett_master.exe' -Profile 720p
(FSR version: F10 menu -> FSR version; FSR 4 needs a 'fsr4' folder beside martinovi.exe)
.\scripts\legion-go-run.ps1 -Game ... -Profile 1080p -Fsr 4 -FsrPath D:\fsr4-int8
Afterwards: python scripts\frametime_stats.py <log> --skip-s 30
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Game,
    [ValidateSet('720p', '1080p')] [string]$Profile = '720p',
    # menu: chosen in the F10 menu (fsr_version, first start 3.1); or fixed for this run.
    [ValidateSet('menu', 'auto', '4', '3.1', '2', 'off')] [string]$Fsr = 'menu',
    # Folder with amd_fidelityfx_loader_dx12.dll (and, for FSR 4 on RDNA 3, a
    # user-supplied amd_fidelityfx_upscaler_dx12.dll). Defaults to .\fsr.
    [string]$FsrPath,
    [ValidateSet('native', 'ultra quality', 'quality', 'balanced', 'performance', 'ultra performance')]
    [string]$Mode,
    [ValidateSet('full', '1 level down', '2 levels down')] [string]$TextureDetail = '1 level down',
    # Draw distance (object LOD, grass, small-object culling), crowd and traffic
    # density in percent; 100 = the title's own (Series S) values.
    [ValidateRange(20, 100)] [int]$DrawScale = 100,
    [ValidateRange(0, 100)] [int]$CrowdDensity = 100,
    [ValidateRange(0, 100)] [int]$TrafficDensity = 100,
    # Performance panel (F9 cycles it): full = frame-time graph, 1%/0.1% low,
    # GPU/CPU load, memory and pools; simple = one line.
    [ValidateSet('full', 'simple', 'off')] [string]$Overlay = 'full',
    [string]$Log,
    [int]$Seconds = 0,
    # Replay the title's whole pipeline creation list at the menu (83k on
    # 1.0.2.1). On a 16 GB handheld that runs at 2 workers for hours, so the
    # profile compiles on first use instead (LARP_LAZY_PIPELINES=1).
    [switch]$FullPipelineReplay,
    # Hardware ray tracing off (LARP_RT=off): rays trace an empty structure.
    [switch]$NoRayTracing,
    # D3D12 device-removed data (breadcrumbs, page faults) for a GPU hang.
    [switch]$Dred,
    # The title's render targets in the old placed layout (1235 MB on the
    # 780M) instead of the tiled one (404 MB, LARP_ALIAS_TILED=force).
    [switch]$NoAliasTiled,
    # Memory chunk of streamed geometry's buffers, KiB (64-4096; 0 = the
    # runtime's 4096) and heap of the title-memory copies, MiB (2-16; 0 = 16).
    # 1024 and 4: the same FPS and about 250 MB less commit on the Legion Go
    # (A/B, LEGION_GO.md).
    [int]$PiecesChunkKb = 1024,
    # The three programs of the title's ground lighting (GTA VI 1.0.2.1) run
    # every other frame (LARP_HALF_RATE_PIPELINES): 35-45 ms of GPU work a
    # frame in the evening becomes about 25, with no visible change
    # (LEGION_GO.md). This switch runs them every frame.
    [switch]$FullRateLighting,
    # More programs to run every other frame, by hash, comma-separated.
    [string]$HalfRateExtra = '',
    # Ground lighting on one frame in this many (2-8).
    [ValidateRange(2, 8)] [int]$LightingRate = 3,
    # The title's recording threads: 5 keeps its own count and its async compute (more turn it off); 0 = the layer's default.
    [ValidateRange(0, 8)] [int]$RecordingThreads = 0,
    [int]$CopySlabMb = 4,
    # Layer and title memory targets (vodka run --card-budget / --stream-budget), MB.
    [int]$CardBudget = 0,
    [int]$StreamBudget = 0,
    [string]$Exe = (Join-Path $PSScriptRoot '..\martinovi.exe')
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$root = Split-Path $Exe
if (-not $FsrPath) {
    # A 'fsr4' folder (the official loader with an FSR 4 upscaler) offers 4, 3.1 and 2.
    $fsr4 = Join-Path $root 'fsr4'
    $FsrPath = if (Test-Path (Join-Path $fsr4 'amd_fidelityfx_upscaler_dx12.dll')) { $fsr4 } else { Join-Path $root 'fsr' }
}
if (-not $Mode) { $Mode = if ($Profile -eq '720p') { 'quality' } else { 'performance' } }
if (-not $Log) { $Log = Join-Path $root ("frametimes-{0}-fsr{1}-{2:yyyyMMdd-HHmmss}.csv" -f $Profile, $Fsr, (Get-Date)) }

$env:LARP_RESOLUTION = if ($Profile -eq '720p') { '1280x720' } else { '1920x1080' }
$env:LARP_FRAME_RATE = '30'
$env:LARP_DISPLAY_MODE = 'borderless'
$env:LARP_TEXTURE_DETAIL = $TextureDetail
$env:LARP_PERF_OVERLAY = @{ full = '1'; simple = 'simple'; off = 'off' }[$Overlay]
foreach ($pair in @(@('LARP_DRAW_SCALE', $DrawScale), @('LARP_CROWD_DENSITY', $CrowdDensity), @('LARP_TRAFFIC_DENSITY', $TrafficDensity))) {
    if ($pair[1] -lt 100) { Set-Item "Env:$($pair[0])" "$($pair[1])%" } else { Remove-Item "Env:$($pair[0])" -ErrorAction SilentlyContinue }
}
$env:LARP_FRAMETIME_LOG = $Log
$env:LARP_LAZY_PIPELINES = if ($FullPipelineReplay) { '0' } else { '1' }
# Free physical RAM sits under 1 GB at the menu on 16 GB: gate the compile by
# commit headroom only (as larp-amd does) and use AMD's maximum of 8 workers.
$env:LARP_PIPELINE_MEMORY_GATE = 'commit'
$env:LARP_PIPELINE_WORKERS = '8'
if ($NoRayTracing) { $env:LARP_RT = 'off' } else { Remove-Item Env:LARP_RT -ErrorAction SilentlyContinue }
if ($Dred) { $env:LARP_D3D12_DRED = '1' } else { Remove-Item Env:LARP_D3D12_DRED -ErrorAction SilentlyContinue }
if ($PiecesChunkKb -gt 0) { $env:LARP_PIECES_CHUNK_KB = "$PiecesChunkKb" } else { Remove-Item Env:LARP_PIECES_CHUNK_KB -ErrorAction SilentlyContinue }
if ($CopySlabMb -gt 0) { $env:LARP_COPY_SLAB_MB = "$CopySlabMb" } else { Remove-Item Env:LARP_COPY_SLAB_MB -ErrorAction SilentlyContinue }
if ($FullRateLighting) { Remove-Item Env:LARP_HALF_RATE_PIPELINES -ErrorAction SilentlyContinue } else { $env:LARP_HALF_RATE_PIPELINES = (('a53a7977fe762268', '2fe078146e7045ff', '5a51983c7d66607b' | ForEach-Object { "$($_):$LightingRate" }) -join ',') + $(if ($HalfRateExtra) { ",$HalfRateExtra" } else { '' }) }
if ($RecordingThreads -gt 0) { $env:LARP_SUBRENDER_WORKERS = "$RecordingThreads" } else { Remove-Item Env:LARP_SUBRENDER_WORKERS -ErrorAction SilentlyContinue }
if ($NoAliasTiled) { Remove-Item Env:LARP_ALIAS_TILED -ErrorAction SilentlyContinue } else { $env:LARP_ALIAS_TILED = 'force' }
# NVIDIA-only paths stay off on the handheld.
$env:LARP_FRAME_GENERATION = 'off'
$env:LARP_REFLEX = 'off'
Remove-Item Env:LARP_DLSS_PATH, Env:LARP_STREAMLINE_DIR, Env:LARP_MFG_UNLOCKER -ErrorAction SilentlyContinue
if ($Fsr -eq 'off') {
    $env:LARP_UPSCALER = 'off'
} else {
    $env:LARP_UPSCALER = 'fsr'
    # The variable takes the render scale as a number (0.33 to 1.0).
    $scale = @{ 'native' = '1.0'; 'ultra quality' = '0.77'; 'quality' = '0.6667'; 'balanced' = '0.58'; 'performance' = '0.5'; 'ultra performance' = '0.334' }
    $env:LARP_UPSCALER_SCALE = $scale[$Mode]
    $env:LARP_FSR_PATH = $FsrPath
    if ($Fsr -eq 'menu') {
        Remove-Item Env:LARP_FSR_VERSION -ErrorAction SilentlyContinue
        # First start on a handheld: FSR 3.1 (FSR 4 costs ~5 ms a frame on a Radeon 780M).
        $dataDir = if ($env:LARP_DATA_DIR) { $env:LARP_DATA_DIR } else { Join-Path $env:LOCALAPPDATA 'larp\data' }
        Get-ChildItem -Path $dataDir -Filter settings.ini -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object {
            $text = [IO.File]::ReadAllText($_.FullName)
            if ($text -match '(?m)^fsr_version[ \t]*=[ \t]*default(?=\r?$)') {
                $text = $text -replace '(?m)^fsr_version[ \t]*=[ \t]*default(?=\r?$)', 'fsr_version = 3.1'
            } elseif ($text -notmatch '(?m)^fsr_version\s*=') {
                $text = $text -replace '(?m)^\[picture\](?=\r?$)', "[picture]`r`nfsr_version = 3.1"
            } else { return }
            [IO.File]::WriteAllText($_.FullName, $text)
        }
    } else {
        $env:LARP_FSR_VERSION = $Fsr
    }
}

Write-Host "MartinoVI Legion Go: $Profile/30, FSR $Fsr ($Mode), textures $TextureDetail, draw $DrawScale%, crowd $CrowdDensity%, traffic $TrafficDensity%, render targets $(if ($NoAliasTiled) { 'placed' } else { 'tiled' }), geometry chunk $(if ($PiecesChunkKb -gt 0) { "$PiecesChunkKb KiB" } else { 'default' }), copy heaps $(if ($CopySlabMb -gt 0) { "$CopySlabMb MiB" } else { 'default' }), ground lighting $(if ($FullRateLighting) { 'every frame' } else { 'every other frame' })"
Write-Host "frame log: $Log"
$console = [IO.Path]::ChangeExtension($Log, '.log')
Write-Host "console log: $console"
$runArgs = @('run', "`"$Game`"", '--execute', '--console', 'series-s')
if ($CardBudget -gt 0) { $runArgs += @('--card-budget', "$CardBudget") }
if ($StreamBudget -gt 0) { $runArgs += @('--stream-budget', "$StreamBudget") }
$runArgs += @('--', '-skipToIIS')
$p = Start-Process -FilePath $Exe -ArgumentList $runArgs `
    -PassThru -NoNewWindow -RedirectStandardOutput $console -RedirectStandardError "$console.err"
if ($Seconds -gt 0) {
    if (-not $p.WaitForExit($Seconds * 1000)) { Stop-Process -Id $p.Id }
} else {
    $p.WaitForExit()
}
Write-Host "exit code $($p.ExitCode); log $Log"
