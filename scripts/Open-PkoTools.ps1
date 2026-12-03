[CmdletBinding()]
param(
    [string] $Executable = 'F:\Projects\PKO-workbench\PKO Tools.exe',
    [switch] $Check
)

$ErrorActionPreference = 'Stop'
$workDir = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '../src-tauri')).FullName
if (-not (Test-Path -LiteralPath $Executable -PathType Leaf)) {
    throw "PKO Tools was not found at '$Executable'. Pass -Executable with the path to your installed PKO Tools.exe."
}
$app = (Get-Item -LiteralPath $Executable).FullName
$stateDir = Join-Path $workDir 'state'

if ($Check) {
    $databases = if (Test-Path -LiteralPath $stateDir -PathType Container) {
        Get-ChildItem -LiteralPath $stateDir -Filter '*.sqlite' -File | Where-Object {
            $_.BaseName -as [guid]
        }
    }
    [pscustomobject]@{
        Executable       = $app
        WorkingDirectory = $workDir
        StateDirectory   = $stateDir
        ProjectDatabases = @($databases | Where-Object { $_ }).Count
    }
    return
}

Start-Process -FilePath $app -WorkingDirectory $workDir -WindowStyle Normal
