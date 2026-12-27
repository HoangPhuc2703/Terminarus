# Builds the Windows release zip in dist/. Used locally and by the release workflow.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$meta = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
$version = ($meta.packages | Where-Object name -eq 'terminarus').version
$name = "terminarus-v$version-windows-x64"
$out = "dist\$name"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\terminarus.exe, target\release\imgcat.exe, LICENSE, README.md, terminarus.example.toml $out

# Licences of the libraries linked into the binary.
$text = [System.Text.StringBuilder]::new()
foreach ($p in $meta.packages | Where-Object name -ne 'terminarus' | Sort-Object name, version) {
    [void]$text.AppendLine("=" * 70)
    [void]$text.AppendLine("$($p.name) $($p.version) - $($p.license)")
    if ($p.repository) { [void]$text.AppendLine($p.repository) }
    $files = Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)'
    foreach ($f in $files) {
        [void]$text.AppendLine("--- $($f.Name)")
        [void]$text.AppendLine([IO.File]::ReadAllText($f.FullName))
    }
}
[IO.File]::WriteAllText("$PWD\$out\THIRD-PARTY-LICENSES.txt", $text.ToString())

$zip = "dist\$name.zip"
Compress-Archive -Path "$out\*" -DestinationPath $zip -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PWD\$zip.sha256", "$hash  $name.zip`n")
Write-Output "$zip"
