# Quita naica de tu usuario en Windows, con sus ajustes.
$bin = "$env:USERPROFILE\.cargo\bin\naica.exe"
if (Get-Process naica -ErrorAction SilentlyContinue | Where-Object Path -eq $bin) { throw 'Close naica first.' }
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'naica.lnk') -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\naica" -ErrorAction SilentlyContinue
cargo uninstall --root "$env:USERPROFILE\.cargo" naica
Write-Host 'naica is uninstalled.'
