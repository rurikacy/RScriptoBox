param([string]$OutputDirectory = (Join-Path $PSScriptRoot '..\src-tauri\icons'))
$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot '..\docs\icon.png'
$tauri = Join-Path $PSScriptRoot '..\node_modules\.bin\tauri.cmd'
$icons = [System.IO.Directory]::CreateTempSubdirectory('RScriptoBox-icons-')
try {
    & $tauri icon $source --output $icons.FullName
    if ($LASTEXITCODE -ne 0) { throw 'Icon generation failed' }
    $null = New-Item -ItemType Directory -Force -Path $OutputDirectory
    Copy-Item -LiteralPath (Join-Path $icons.FullName '32x32.png') -Destination (Join-Path $OutputDirectory '32.png')
    Copy-Item -LiteralPath (Join-Path $icons.FullName '128x128@2x.png') -Destination (Join-Path $OutputDirectory '256.png')
    Copy-Item -LiteralPath (Join-Path $icons.FullName 'icon.ico') -Destination (Join-Path $OutputDirectory 'icon.ico')
} finally {
    if ($icons.Parent.FullName -eq [System.IO.Path]::TrimEndingDirectorySeparator([System.IO.Path]::GetTempPath()) -and $icons.Name.StartsWith('RScriptoBox-icons-')) {
        Remove-Item -LiteralPath $icons.FullName -Recurse -Force
    }
}
