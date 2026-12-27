$ErrorActionPreference = "Stop"

$exe = "C:\Users\hp\.cargo\bin\ink_engine.exe"
$root = "d:\work\ink engine\ink_engine"
$showcase = Join-Path $root "showcase\v1_release"
$outDir = Join-Path $showcase "bench_tmp"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$jobs = @(
    @{ Name = "bio";   Scene = (Join-Path $showcase "v1_bio_explainer.yaml"); Audio = (Join-Path $showcase "bio_audio.wav");   Srt = (Join-Path $showcase "bio_bilingual.srt");   Frames = 150; Theme = "kurzgesagt_vector" },
    @{ Name = "anime"; Scene = (Join-Path $showcase "v1_anime_clash.yaml");   Audio = (Join-Path $showcase "anime_audio.wav"); Srt = (Join-Path $showcase "anime_bilingual.srt"); Frames = 135; Theme = "tinted_engraving" }
)

$threadCounts = @(1, 4, 8)
$results = @()

foreach ($job in $jobs) {
    foreach ($t in $threadCounts) {
        $mp4 = Join-Path $outDir "$($job.Name)_t$($t).mp4"
        $argList = @(
            "render",
            "`"$($job.Scene)`"",
            "--audio", "`"$($job.Audio)`"",
            "--srt", "`"$($job.Srt)`"",
            "--threads", "$t",
            "--out", "`"$mp4`""
        )
        Write-Host "Running $($job.Name)_t$t ($($job.Frames)f)..."
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $proc = Start-Process -FilePath $exe -ArgumentList $argList -PassThru -NoNewWindow
        $null = $proc.Handle
        $peakBytes = 0L
        while (-not $proc.HasExited) {
            try {
                $proc.Refresh()
                if ($proc.PeakWorkingSet64 -gt $peakBytes) {
                    $peakBytes = $proc.PeakWorkingSet64
                }
            } catch {}
            Start-Sleep -Milliseconds 50
        }
        $proc.WaitForExit()
        $sw.Stop()
        try {
            $proc.Refresh()
            if ($proc.PeakWorkingSet64 -gt $peakBytes) {
                $peakBytes = $proc.PeakWorkingSet64
            }
        } catch {}

        if ($null -ne $proc.ExitCode -and $proc.ExitCode -ne 0) {
            throw "Benchmark $($job.Name)_t$t failed with exit code $($proc.ExitCode)"
        }

        $elapsed = [Math]::Round($sw.Elapsed.TotalSeconds, 3)
        $fps = [Math]::Round($job.Frames / $sw.Elapsed.TotalSeconds, 2)
        $msPerFrame = [Math]::Round(($sw.Elapsed.TotalMilliseconds) / $job.Frames, 2)
        $peakMb = [Math]::Round($peakBytes / 1MB, 2)

        Write-Host ("  -> {0}s | {1} FPS | {2} ms/f | Peak RAM {3} MB" -f $elapsed, $fps, $msPerFrame, $peakMb)
        $results += [PSCustomObject]@{
            run          = "$($job.Name)_t$t"
            scene        = $job.Name
            theme        = $job.Theme
            threads      = $t
            frames       = $job.Frames
            elapsed_s    = $elapsed
            fps          = $fps
            ms_per_frame = $msPerFrame
            peak_ram_mb  = $peakMb
        }

        Write-Host "  Cooldown 20s..."
        Start-Sleep -Seconds 20
    }
}

$jsonPath = Join-Path $root "benchmarks\v1_benchmark_results.json"
$results | ConvertTo-Json -Depth 4 | Set-Content -Path $jsonPath -Encoding UTF8
Write-Host "Saved $jsonPath"
Remove-Item -Recurse -Force $outDir -ErrorAction SilentlyContinue
