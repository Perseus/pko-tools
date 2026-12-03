[CmdletBinding()]
param(
    [string]$ClientDir = "E:\gamedev\mp-client-source\Client\client",
    [string[]]$CharacterId = @("1", "2", "3", "4"),
    [string]$WorkRoot,
    [int]$RunSeconds = 20
)

$ErrorActionPreference = "Stop"

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..")).Path
if (-not $WorkRoot) {
    $WorkRoot = Join-Path $repoRoot "tmp\pko-client-runtime"
}

$clientRoot = (Resolve-Path -LiteralPath $ClientDir).Path
$runId = Get-Date -Format "yyyyMMdd-HHmmss"
$runRoot = Join-Path $WorkRoot $runId
$stageRoot = Join-Path $runRoot "generated"
$sandboxRoot = Join-Path $runRoot "client"
$characterIds = foreach ($value in $CharacterId) {
    foreach ($id in ($value -split ",")) {
        if ($id.Trim().Length -gt 0) {
            [int]$id.Trim()
        }
    }
}

function New-Directory {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        New-Item -ItemType Directory -Path $Path | Out-Null
    }
}

function New-Junction {
    param(
        [string]$Path,
        [string]$Target
    )
    New-Directory -Path (Split-Path -Parent $Path)
    New-Item -ItemType Junction -Path $Path -Target $Target | Out-Null
}

function New-HardLinkFile {
    param(
        [string]$Path,
        [string]$Target
    )
    New-Directory -Path (Split-Path -Parent $Path)
    New-Item -ItemType HardLink -Path $Path -Target $Target | Out-Null
}

function Get-RelativePathCompat {
    param(
        [string]$Base,
        [string]$Path
    )

    $basePath = [System.IO.Path]::GetFullPath($Base)
    if (-not $basePath.EndsWith([System.IO.Path]::DirectorySeparatorChar)) {
        $basePath += [System.IO.Path]::DirectorySeparatorChar
    }
    $pathValue = [System.IO.Path]::GetFullPath($Path)
    $baseUri = New-Object System.Uri($basePath)
    $pathUri = New-Object System.Uri($pathValue)
    [System.Uri]::UnescapeDataString($baseUri.MakeRelativeUri($pathUri).ToString()).Replace(
        [System.IO.Path]::AltDirectorySeparatorChar,
        [System.IO.Path]::DirectorySeparatorChar
    )
}

function New-HardLinkMirror {
    param(
        [string]$Source,
        [string]$Destination
    )

    New-Directory -Path $Destination

    Get-ChildItem -LiteralPath $Source -Recurse -Directory -Force | ForEach-Object {
        $relative = Get-RelativePathCompat -Base $Source -Path $_.FullName
        New-Directory -Path (Join-Path $Destination $relative)
    }

    Get-ChildItem -LiteralPath $Source -Recurse -File -Force | ForEach-Object {
        $relative = Get-RelativePathCompat -Base $Source -Path $_.FullName
        New-HardLinkFile -Path (Join-Path $Destination $relative) -Target $_.FullName
    }
}

function Copy-OverlayFile {
    param(
        [string]$Source,
        [string]$Destination
    )

    New-Directory -Path (Split-Path -Parent $Destination)
    if (Test-Path -LiteralPath $Destination) {
        Remove-Item -LiteralPath $Destination -Force
    }
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
}

function New-ClientSandbox {
    param(
        [string]$SourceClient,
        [string]$DestinationClient
    )

    New-Directory -Path $DestinationClient

    Get-ChildItem -LiteralPath $SourceClient -File -Force | ForEach-Object {
        New-HardLinkFile -Path (Join-Path $DestinationClient $_.Name) -Target $_.FullName
    }

    Get-ChildItem -LiteralPath $SourceClient -Directory -Force | ForEach-Object {
        $name = $_.Name
        $sourcePath = $_.FullName
        $destPath = Join-Path $DestinationClient $name

        switch ($name.ToLowerInvariant()) {
            "animation" {
                New-HardLinkMirror -Source $sourcePath -Destination $destPath
            }
            "model" {
                New-Directory -Path $destPath
                Get-ChildItem -LiteralPath $sourcePath -File -Force | ForEach-Object {
                    New-HardLinkFile -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                }
                Get-ChildItem -LiteralPath $sourcePath -Directory -Force | ForEach-Object {
                    if ($_.Name -ieq "character") {
                        New-HardLinkMirror -Source $_.FullName -Destination (Join-Path $destPath $_.Name)
                    } else {
                        New-Junction -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                    }
                }
            }
            "texture" {
                New-Directory -Path $destPath
                Get-ChildItem -LiteralPath $sourcePath -File -Force | ForEach-Object {
                    New-HardLinkFile -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                }
                Get-ChildItem -LiteralPath $sourcePath -Directory -Force | ForEach-Object {
                    if ($_.Name -ieq "character") {
                        New-HardLinkMirror -Source $_.FullName -Destination (Join-Path $destPath $_.Name)
                    } else {
                        New-Junction -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                    }
                }
            }
            "scripts" {
                New-Directory -Path $destPath
                Get-ChildItem -LiteralPath $sourcePath -File -Force | ForEach-Object {
                    if ($_.Name -ieq "kop.cfg") {
                        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $destPath $_.Name)
                    } else {
                        New-HardLinkFile -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                    }
                }
                Get-ChildItem -LiteralPath $sourcePath -Directory -Force | ForEach-Object {
                    New-Junction -Path (Join-Path $destPath $_.Name) -Target $_.FullName
                }
            }
            { $_ -in @("log", "log1", "logfile", "cached", "user") } {
                New-Directory -Path $destPath
            }
            default {
                New-Junction -Path $destPath -Target $sourcePath
            }
        }
    }
}

function Set-RuntimeKopConfig {
    param(
        [string]$SandboxClient,
        [int[]]$Ids
    )

    $kopCfg = Join-Path $SandboxClient "scripts\kop.cfg"
    $cfg = Get-Content -LiteralPath $kopCfg -Raw
    $y = 2782
    $chaLines = foreach ($id in $Ids) {
        "cha = $id,2202,$y"
        $y -= 100
    }
    $section = "[Character Display]`r`n" + ($chaLines -join "`r`n") + "`r`nleft_hand =`r`nright_hand =`r`n"
    $cfg = [regex]::Replace($cfg, "(?ms)^\[Character Display\].*?(?=^\[)", $section + "`r`n")
    $cfg = [regex]::Replace($cfg, "(?m)^fullscreen\s*=.*$", "fullscreen = 0")
    $cfg = [regex]::Replace($cfg, "(?m)^music\s*=.*$", "music = 0")
    $cfg = [regex]::Replace($cfg, "(?m)^enable_lg\s*=.*$", "enable_lg = 1")
    $cfg = [regex]::Replace($cfg, "(?m)^enable_lg_msg\s*=.*$", "enable_lg_msg = 0")
    Set-Content -LiteralPath $kopCfg -Value $cfg -NoNewline
}

function Copy-GeneratedAssetsIntoSandbox {
    param(
        [string]$GeneratedRoot,
        [string]$SandboxClient
    )

    $importRoot = Join-Path $GeneratedRoot "pko-tools\imports\character"
    $copied = 0
    foreach ($entry in @(
        @{ Source = "animation"; Destination = "animation" },
        @{ Source = "model\character"; Destination = "model\character" },
        @{ Source = "texture\character"; Destination = "texture\character" }
    )) {
        $sourceDir = Join-Path $importRoot $entry.Source
        if (-not (Test-Path -LiteralPath $sourceDir)) {
            continue
        }

        foreach ($file in Get-ChildItem -LiteralPath $sourceDir -File -Force) {
            Copy-OverlayFile -Source $file.FullName -Destination (Join-Path (Join-Path $SandboxClient $entry.Destination) $file.Name)
            $copied += 1
        }
    }
    return $copied
}

function Get-FileSha256Compat {
    param([string]$Path)

    $sha = [System.Security.Cryptography.SHA256]::Create()
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        ($sha.ComputeHash($stream) | ForEach-Object { $_.ToString("x2") }) -join ""
    } finally {
        $stream.Dispose()
        $sha.Dispose()
    }
}

function Test-GeneratedAssetsByteIdentical {
    param(
        [string]$GeneratedRoot,
        [string]$SourceClient
    )

    $importRoot = Join-Path $GeneratedRoot "pko-tools\imports\character"
    $failures = New-Object System.Collections.Generic.List[string]
    $checked = 0

    foreach ($entry in @(
        @{ Source = "animation"; Golden = "animation" },
        @{ Source = "model\character"; Golden = "model\character" },
        @{ Source = "texture\character"; Golden = "texture\character" }
    )) {
        $sourceDir = Join-Path $importRoot $entry.Source
        if (-not (Test-Path -LiteralPath $sourceDir)) {
            continue
        }

        foreach ($file in Get-ChildItem -LiteralPath $sourceDir -File -Force) {
            $goldenPath = Join-Path (Join-Path $SourceClient $entry.Golden) $file.Name
            if (-not (Test-Path -LiteralPath $goldenPath)) {
                $failures.Add("Golden file missing for generated $($entry.Source)\$($file.Name): $goldenPath")
                continue
            }

            $checked += 1
            $generatedHash = Get-FileSha256Compat -Path $file.FullName
            $goldenHash = Get-FileSha256Compat -Path $goldenPath
            if ($generatedHash -ne $goldenHash) {
                $failures.Add("Generated file differs from golden: $($entry.Source)\$($file.Name)")
            }
        }
    }

    [pscustomobject]@{
        Compatible = $failures.Count -eq 0
        CheckedCount = $checked
        Failures = $failures
    }
}

function Invoke-ClientRuntime {
    param(
        [string]$SandboxClient,
        [int]$Seconds
    )

    $exe = Join-Path $SandboxClient "system\GameD.exe"
    $started = Get-Date
    $p = Start-Process -FilePath $exe -ArgumentList "startgame editor" -WorkingDirectory $SandboxClient -WindowStyle Hidden -PassThru
    Start-Sleep -Seconds $Seconds
    $p.Refresh()

    $state = "exited"
    if (-not $p.HasExited) {
        $null = $p.CloseMainWindow()
        Start-Sleep -Seconds 2
        $p.Refresh()
        if (-not $p.HasExited) {
            Stop-Process -Id $p.Id -Force
            Start-Sleep -Seconds 1
            $p.Refresh()
            $state = "killed-after-timeout"
        } else {
            $state = "closed"
        }
    }

    [pscustomobject]@{
        ProcessId = $p.Id
        State = $state
        ExitCode = if ($p.HasExited) { $p.ExitCode } else { $null }
        StartedAt = $started
    }
}

function Test-RuntimeLogs {
    param([string]$SandboxClient)

    $logDir = Join-Path $SandboxClient "log"
    $mainPos = Join-Path $logDir "main_cha_pos.log"
    $failureFiles = @(
        "error.log",
        "nofind(m).log",
        "nofind(t).log",
        "nofind(s).log",
        "nofind(e).log"
    )

    $failures = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path -LiteralPath $mainPos)) {
        $failures.Add("main_cha_pos.log was not created")
    } elseif ((Get-Item -LiteralPath $mainPos).Length -eq 0) {
        $failures.Add("main_cha_pos.log is empty")
    }

    foreach ($file in $failureFiles) {
        $path = Join-Path $logDir $file
        if ((Test-Path -LiteralPath $path) -and (Get-Item -LiteralPath $path).Length -gt 0) {
            $failures.Add("$file is non-empty")
        }
    }

    $pattern = "msgLoadPart|CGameScene::AddCharacter\(\)|GetChaRecordInfo|Invalid ID|no model file|Failed with file"
    $matches = Get-ChildItem -LiteralPath $logDir -File -Filter "*.log" -ErrorAction SilentlyContinue |
        Select-String -Pattern $pattern -ErrorAction SilentlyContinue
    foreach ($match in $matches) {
        $failures.Add("$($match.Path):$($match.LineNumber): $($match.Line)")
    }

    [pscustomobject]@{
        Compatible = $failures.Count -eq 0
        Failures = $failures
        LogDir = $logDir
        MainPositionLog = $mainPos
    }
}

New-Directory -Path $runRoot
New-Directory -Path $stageRoot

Write-Host "Repo: $repoRoot"
Write-Host "Client: $clientRoot"
Write-Host "Run root: $runRoot"

foreach ($id in $characterIds) {
    $outDir = Join-Path $stageRoot "character-$id"
    New-Directory -Path $outDir
    Write-Host "Generating character $id roundtrip assets..."
    & cargo run --quiet --manifest-path (Join-Path $repoRoot "src-tauri\Cargo.toml") --example character_roundtrip_stage -- $clientRoot $outDir --char-id $id
    if ($LASTEXITCODE -ne 0) {
        throw "cargo generation failed for character $id"
    }
}

$byteIdentityCount = 0
foreach ($id in $characterIds) {
    $identityResult = Test-GeneratedAssetsByteIdentical -GeneratedRoot (Join-Path $stageRoot "character-$id") -SourceClient $clientRoot
    $byteIdentityCount += $identityResult.CheckedCount
    if (-not $identityResult.Compatible) {
        $identityResult
        Write-Error "Generated character $id assets are not byte-identical to the golden client files."
    }
}
Write-Host "Byte-identical generated files checked: $byteIdentityCount"

Write-Host "Creating isolated client sandbox..."
New-ClientSandbox -SourceClient $clientRoot -DestinationClient $sandboxRoot
Set-RuntimeKopConfig -SandboxClient $sandboxRoot -Ids $characterIds

$overlayCount = 0
foreach ($id in $characterIds) {
    $overlayCount += Copy-GeneratedAssetsIntoSandbox -GeneratedRoot (Join-Path $stageRoot "character-$id") -SandboxClient $sandboxRoot
}

Write-Host "Overlayed generated files: $overlayCount"
Write-Host "Launching PKO client runtime smoke test..."
$processResult = Invoke-ClientRuntime -SandboxClient $sandboxRoot -Seconds $RunSeconds
$logResult = Test-RuntimeLogs -SandboxClient $sandboxRoot

$processResult
$logResult

if (-not $logResult.Compatible) {
    Write-Error "Runtime verification failed. See $($logResult.LogDir)"
}

Write-Host "Runtime verification passed. Logs: $($logResult.LogDir)"
