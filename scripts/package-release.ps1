$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$package = cargo pkgid --locked -p flowptt
if ($LASTEXITCODE) { throw 'cargo could not tell the version' }
$name = "FlowPTT-v$($package -replace '^.*[#@]')-windows-x64"

$out = 'target/release-package'
$staging = 'target/release-staging'
Remove-Item -Recurse -Force $out, $staging -ErrorAction Ignore
$folder = New-Item -ItemType Directory "$staging/$name"
Copy-Item target/release/flowptt.exe, LICENSE-MIT, LICENSE-APACHE, target/THIRD-PARTY-LICENSES.txt $folder

$null = New-Item -ItemType Directory $out
Compress-Archive -Path $folder -DestinationPath "$out/$name.zip"
Remove-Item -Recurse $staging
"Saved $out/$name.zip"
