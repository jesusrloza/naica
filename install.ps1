# Instala naica en Windows para tu usuario; repitelo para actualizar. En Linux y macOS: install.sh
# Sin acentos: Windows PowerShell 5 los leeria mal.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$bin = "$env:USERPROFILE\.cargo\bin\naica.exe"
$data = "$env:LOCALAPPDATA\naica"
# Windows no deja sustituir un programa en marcha, y cerrarlo perderia lo que se este editando.
if (Get-Process naica -ErrorAction SilentlyContinue | Where-Object Path -eq $bin) { throw 'Close naica first.' }
cargo install --locked --path . --root "$env:USERPROFILE\.cargo"
if ($LASTEXITCODE -ne 0) { throw 'cargo install failed' }
New-Item -ItemType Directory -Force $data | Out-Null
Copy-Item assets\naica.ico $data
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'naica.lnk'))
$link.TargetPath = $bin
$link.IconLocation = "$data\naica.ico"
$link.Save()
Write-Host 'Done: look for naica in the Start menu.'
