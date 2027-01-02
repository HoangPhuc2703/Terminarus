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

# Microsoft's current ConPTY, shipped beside the binary: text output is several times
# faster than with the one built into Windows. Pinned by hash.
$conpty = '1.25.261218001'
$conptyHash = '86e2d70f26646b6d717471d31d3c66651de9c2d96fd3e893a798e1682c9054ed'
$cache = "target\conpty-$conpty"
$pkg = "$cache\conpty.zip"
if (-not (Test-Path $pkg)) {
    New-Item -ItemType Directory -Force $cache | Out-Null
    $id = 'microsoft.windows.console.conpty'
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing -OutFile $pkg "https://api.nuget.org/v3-flatcontainer/$id/$conpty/$id.$conpty.nupkg"
}
if ((Get-FileHash $pkg -Algorithm SHA256).Hash -ne $conptyHash) { throw "$pkg does not match the expected hash" }
Expand-Archive $pkg "$cache\unpacked" -Force
Copy-Item "$cache\unpacked\runtimes\win-x64\native\conpty.dll", "$cache\unpacked\build\native\runtimes\x64\OpenConsole.exe" $out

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
[void]$text.AppendLine("=" * 70)
[void]$text.AppendLine("Microsoft.Windows.Console.ConPTY $conpty (conpty.dll, OpenConsole.exe) - MIT")
[void]$text.AppendLine("https://github.com/microsoft/terminal")
[void]$text.AppendLine(@'
MIT License

Copyright (c) Microsoft Corporation. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
'@)
[IO.File]::WriteAllText("$PWD\$out\THIRD-PARTY-LICENSES.txt", $text.ToString())

$zip = "dist\$name.zip"
Compress-Archive -Path "$out\*" -DestinationPath $zip -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PWD\$zip.sha256", "$hash  $name.zip`n")
Write-Output "$zip"
