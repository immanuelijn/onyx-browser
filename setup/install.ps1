# TP installer: copies TP into %LOCALAPPDATA%\Programs\TP and adds shortcuts. No admin rights needed.
# Running it again updates TP; your profile (logins, cookies) in %LOCALAPPDATA%\TP stays.
$ErrorActionPreference = 'Stop'

$dest = Join-Path $env:LOCALAPPDATA 'Programs\TP'

# TP (or TP Lite) still running, including background processes, would lock its files.
$running = { Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$dest\*" } }
if (& $running) {
    Read-Host 'TP is open. Press Enter to close it and continue (or close this window to cancel)'
    & $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    if (& $running) { throw 'TP could not be closed. Restart your PC, then run setup again.' }
}

Write-Host 'Installing TP...'
New-Item -ItemType Directory -Force $dest | Out-Null
# Remove the previous version's program files. 'profile' is TP Lite's old profile; keep it.
Get-ChildItem $dest | Where-Object { $_.Name -ne 'profile' } | Remove-Item -Recurse -Force
if (Test-Path $env:TP_PAYLOAD -PathType Container) {
    Copy-Item -Recurse -Force (Join-Path $env:TP_PAYLOAD '*') $dest   # unzipped Install-TP.cmd folder
} else {
    Expand-Archive -Force $env:TP_PAYLOAD $dest                         # TP-Setup.exe's built-in zip
}
# Files from a downloaded zip are marked "from the internet"; clear that so TP.exe starts without prompts.
Get-ChildItem $dest -Recurse -File | Unblock-File

Write-Host 'Adding shortcuts...'
$shell = New-Object -ComObject WScript.Shell
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
foreach ($dir in @([Environment]::GetFolderPath('Desktop'), $startMenu)) {
    $link = $shell.CreateShortcut((Join-Path $dir 'TP.lnk'))
    $link.TargetPath = Join-Path $dest 'TP.exe'
    $link.WorkingDirectory = $dest
    $link.IconLocation = (Join-Path $dest 'ui\icon.ico') + ',0'
    $link.Description = 'TP (True Privacy)'
    $link.Save()
}

Write-Host "Done. TP is installed in $dest"
Start-Process (Join-Path $dest 'TP.exe')
