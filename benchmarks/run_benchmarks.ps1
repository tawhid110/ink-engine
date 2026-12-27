$ErrorActionPreference = "Stop"

$RootDir = "d:\work\ink engine\ink_engine"
$BenchDir = Join-Path $RootDir "benchmarks"
$RenderDir = Join-Path $RootDir "renders"
$ProgressPath = Join-Path $RenderDir "render_progress.json"
$OutJson = Join-Path $BenchDir "benchmark_results.json"
$ExePath = (Get-Command ink_engine.exe -ErrorAction Stop).Source

New-Item -ItemType Directory -Force -Path $RenderDir | Out-Null

function Write-ProgressTelemetry {
    param(
        [string]$Stage,
        [int]$CompletedFrames,
        [int]$TotalFrames,
        [double]$Fps,
        [double]$EtaSec
    )
    $pct = if ($TotalFrames -gt 0) { [math]::Round(($CompletedFrames / $TotalFrames) * 100.0, 1) } else { 0.0 }
    $obj = [ordered]@{
        stage = $Stage
        completed_frames = $CompletedFrames
        total_frames = $TotalFrames
        percent = $pct
        fps = [math]::Round($Fps, 2)
        eta_seconds = [math]::Round($EtaSec, 1)
        updated_at = (Get-Date).ToString("o")
    }
    try {
        $obj | ConvertTo-Json -Depth 4 | Set-Content -Path $ProgressPath -Encoding UTF8 -ErrorAction Stop
    } catch { }
}

function Invoke-InkBenchmark {
    param(
        [string]$Label,
        [string[]]$ArgsList,
        [string]$OutMp4
    )

    Write-Host ">>> Starting: $Label"
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $ExePath
    $psi.Arguments = ($ArgsList | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' '
    $psi.WorkingDirectory = $RootDir
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    [void]$proc.Start()
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()

    $peakWs = [int64]0
    while (-not $proc.HasExited) {
        try {
            $proc.Refresh()
            if ($proc.PeakWorkingSet64 -gt $peakWs) {
                $peakWs = $proc.PeakWorkingSet64
            }
        } catch { }
        Start-Sleep -Milliseconds 100
    }
    $proc.WaitForExit()
    $sw.Stop()

    try {
        $proc.Refresh()
        if ($proc.PeakWorkingSet64 -gt $peakWs) {
            $peakWs = $proc.PeakWorkingSet64
        }
    } catch { }

    $stdout = $stdoutTask.GetAwaiter().GetResult()
    $stderr = $stderrTask.GetAwaiter().GetResult()

    if ($proc.ExitCode -ne 0) {
        throw "Benchmark '$Label' failed with exit code $($proc.ExitCode).`nSTDOUT: $stdout`nSTDERR: $stderr"
    }

    $encoder = "unknown"
    $engineSec = $null
    if ($stdout -match 'Done \(([^)]+)\) in ([0-9.]+)s') {
        $encoder = $matches[1]
        $engineSec = [double]$matches[2]
    }
    $fallbackTriggered = ($stderr -match 'falling back to libx264')

    $probeRaw = & ffprobe -v error -select_streams v:0 `
        -show_entries stream=codec_name,width,height,r_frame_rate,nb_frames,duration,bit_rate `
        -show_entries format=size,bit_rate `
        -of json $OutMp4
    if ($LASTEXITCODE -ne 0) {
        throw "ffprobe failed for '$OutMp4'"
    }
    $probe = $probeRaw | ConvertFrom-Json
    $stream = $probe.streams[0]
    $format = $probe.format

    $nbFrames = [int]$stream.nb_frames
    $wallSec = [math]::Round($sw.Elapsed.TotalSeconds, 3)
    $engSecFinal = if ($null -ne $engineSec) { $engineSec } else { $wallSec }
    $fpsEff = if ($engSecFinal -gt 0) { [math]::Round($nbFrames / $engSecFinal, 3) } else { 0.0 }
    $msPerFrame = if ($nbFrames -gt 0) { [math]::Round(($engSecFinal * 1000.0) / $nbFrames, 2) } else { 0.0 }
    $sizeBytes = [int64]$format.size
    $sizeMb = [math]::Round($sizeBytes / 1048576.0, 3)
    $bitrateMbps = if ($format.bit_rate) { [math]::Round(([double]$format.bit_rate) / 1000000.0, 3) } else { 0.0 }
    $peakRamMb = [math]::Round($peakWs / 1048576.0, 2)

    Write-Host "<<< Done: $Label | ${engSecFinal}s (${wallSec}s wall) | $fpsEff FPS | ${msPerFrame} ms/f | PeakRAM=${peakRamMb} MB | $encoder | ${sizeMb} MB | ${bitrateMbps} Mbps"

    return [ordered]@{
        label = $Label
        output_file = $OutMp4
        frames = $nbFrames
        width = [int]$stream.width
        height = [int]$stream.height
        r_frame_rate = $stream.r_frame_rate
        duration_sec = [double]$stream.duration
        encoder = $encoder
        codec = $stream.codec_name
        fallback_to_libx264 = [bool]$fallbackTriggered
        engine_render_sec = $engSecFinal
        wall_clock_sec = $wallSec
        effective_fps = $fpsEff
        ms_per_frame = $msPerFrame
        peak_ram_mb = $peakRamMb
        size_bytes = $sizeBytes
        size_mb = $sizeMb
        bitrate_mbps = $bitrateMbps
        stdout = $stdout.Trim()
        stderr = $stderr.Trim()
    }
}

$scenes = @(
    @{ id = "scene_01"; name = "Tier 1 - Minimal Engraving"; json = "benchmarks\scene_01_minimal.json"; mp4 = "benchmarks\render_01_minimal.mp4"; theme = "engraving"; schematics = 0; actors = 0; hatched_polys = 0; expected_frames = 300 },
    @{ id = "scene_02"; name = "Tier 2 - Blueprint Baseline + Glow"; json = "benchmarks\scene_02_blueprint_baseline.json"; mp4 = "benchmarks\render_02_blueprint_baseline.mp4"; theme = "blueprint"; schematics = 2; actors = 0; hatched_polys = 0; expected_frames = 300 },
    @{ id = "scene_03"; name = "Tier 3 - Single Actor (Engraving)"; json = "benchmarks\scene_03_single_actor_engraving.json"; mp4 = "benchmarks\render_03_single_actor_engraving.mp4"; theme = "engraving"; schematics = 6; actors = 1; hatched_polys = 6; expected_frames = 300 },
    @{ id = "scene_04"; name = "Tier 4 - Heavy Schematics (Blueprint)"; json = "benchmarks\scene_04_heavy_schematics_blueprint.json"; mp4 = "benchmarks\render_04_heavy_schematics_blueprint.mp4"; theme = "blueprint"; schematics = 20; actors = 1; hatched_polys = 17; expected_frames = 300 },
    @{ id = "scene_05"; name = "Tier 5 - Multi-Actor Duel (Engraving)"; json = "benchmarks\scene_05_multi_actor_duel_engraving.json"; mp4 = "benchmarks\render_05_multi_actor_duel_engraving.mp4"; theme = "engraving"; schematics = 4; actors = 4; hatched_polys = 12; expected_frames = 300 },
    @{ id = "scene_06"; name = "Tier 6 - Extreme Stress (Blueprint)"; json = "benchmarks\scene_06_extreme_stress_blueprint.json"; mp4 = "benchmarks\render_06_extreme_stress_blueprint.mp4"; theme = "blueprint"; schematics = 32; actors = 6; hatched_polys = 36; expected_frames = 300 }
)

$totalFramesAll = 2100 # 6*300 + 150 + 150
$doneFrames = 0
$totalTimer = [System.Diagnostics.Stopwatch]::StartNew()
$results = @()

foreach ($s in $scenes) {
    $avgFps = if ($doneFrames -gt 0) { $doneFrames / [math]::Max($totalTimer.Elapsed.TotalSeconds, 0.001) } else { 3.0 }
    $eta = ($totalFramesAll - $doneFrames) / [math]::Max($avgFps, 0.1)
    Write-ProgressTelemetry -Stage "Rendering $($s.id): $($s.name)" -CompletedFrames $doneFrames -TotalFrames $totalFramesAll -Fps $avgFps -EtaSec $eta

    $outPath = Join-Path $RootDir $s.mp4
    $res = Invoke-InkBenchmark -Label $s.id -ArgsList @("render", $s.json, "--out", $s.mp4) -OutMp4 $outPath
    $res["name"] = $s.name
    $res["scene_json"] = $s.json
    $res["theme"] = $s.theme
    $res["schematics"] = $s.schematics
    $res["actors"] = $s.actors
    $res["hatched_polys_per_frame"] = $s.hatched_polys
    $results += $res
    $doneFrames += $res.frames
}

# O(F^2) Verlet Scarf Half-Split Probe on Scene 05
$splitResults = @()
foreach ($half in @(
    @{ id = "split_05_first_half"; label = "Scene 05 frames 0..150 (0..5s)"; start = "0"; end = "5"; mp4 = "benchmarks\split_05_first_half.mp4" },
    @{ id = "split_05_second_half"; label = "Scene 05 frames 150..300 (5..10s)"; start = "5"; end = "10"; mp4 = "benchmarks\split_05_second_half.mp4" }
)) {
    $avgFps = if ($doneFrames -gt 0) { $doneFrames / [math]::Max($totalTimer.Elapsed.TotalSeconds, 0.001) } else { 3.0 }
    $eta = ($totalFramesAll - $doneFrames) / [math]::Max($avgFps, 0.1)
    Write-ProgressTelemetry -Stage "O(F^2) Probe: $($half.label)" -CompletedFrames $doneFrames -TotalFrames $totalFramesAll -Fps $avgFps -EtaSec $eta

    $outPath = Join-Path $RootDir $half.mp4
    $res = Invoke-InkBenchmark -Label $half.id -ArgsList @("render", "benchmarks\scene_05_multi_actor_duel_engraving.json", "--out", $half.mp4, "--start", $half.start, "--end", $half.end) -OutMp4 $outPath
    $res["description"] = $half.label
    $splitResults += $res
    $doneFrames += $res.frames
}

$totalTimer.Stop()
Write-ProgressTelemetry -Stage "Completed all 6 benchmarks + O(F^2) probe" -CompletedFrames $doneFrames -TotalFrames $doneFrames -Fps ($doneFrames / [math]::Max($totalTimer.Elapsed.TotalSeconds, 0.001)) -EtaSec 0.0

$cpuName = $env:PROCESSOR_IDENTIFIER
$cpuCores = $null
$cpuLogical = [int]$env:NUMBER_OF_PROCESSORS
$ramGb = $null
try {
    $cpuInfo = Get-CimInstance Win32_Processor -ErrorAction Stop | Select-Object -First 1 Name, NumberOfCores, NumberOfLogicalProcessors
    $memInfo = Get-CimInstance Win32_ComputerSystem -ErrorAction Stop | Select-Object TotalPhysicalMemory
    $cpuName = $cpuInfo.Name
    $cpuCores = $cpuInfo.NumberOfCores
    $cpuLogical = $cpuInfo.NumberOfLogicalProcessors
    $ramGb = [math]::Round($memInfo.TotalPhysicalMemory / 1073741824.0, 2)
} catch {
    Write-Host "Note: Get-CimInstance unavailable in this environment; using environment variables for hardware metadata."
}

$payload = [ordered]@{
    timestamp = (Get-Date).ToString("o")
    exe_path = $ExePath
    hardware = [ordered]@{
        cpu = $cpuName
        cores = $cpuCores
        logical_processors = $cpuLogical
        ram_gb = $ramGb
    }
    total_benchmark_sec = [math]::Round($totalTimer.Elapsed.TotalSeconds, 3)
    scenes = $results
    verlet_scaling_probe = $splitResults
}

$payload | ConvertTo-Json -Depth 6 | Set-Content -Path $OutJson -Encoding UTF8
$totalSecRounded = [math]::Round($totalTimer.Elapsed.TotalSeconds, 2)
Write-Output "=== SAVED RESULTS TO $OutJson (total ${totalSecRounded}s) ==="
