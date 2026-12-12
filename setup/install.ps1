# Onyx installer: copies Onyx into %LOCALAPPDATA%\Programs\Onyx and adds shortcuts. No admin rights needed.
# Running it again updates Onyx; your profile (logins, cookies, settings) in %LOCALAPPDATA%\Onyx stays.
# Onyx used to be called TP: setup removes TP's program files and shortcuts, and Onyx moves TP's profile on first start.
$ErrorActionPreference = 'Stop'

$dest = Join-Path $env:LOCALAPPDATA 'Programs\Onyx'
$oldDest = Join-Path $env:LOCALAPPDATA 'Programs\TP'

# Onyx (or old TP) still running, including background processes, would lock its files.
$running = { Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$dest\*" -or $_.Path -like "$oldDest\*" } }
if (& $running) {
    Read-Host 'Onyx (or TP) is open. Press Enter to close it and continue (or close this window to cancel)'
    & $running | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    if (& $running) { throw 'Onyx could not be closed. Restart your PC, then run setup again.' }
}

Write-Host 'Installing Onyx...'
New-Item -ItemType Directory -Force $dest | Out-Null
Get-ChildItem $dest | Remove-Item -Recurse -Force   # the previous version's program files
if (Test-Path $env:ONYX_PAYLOAD -PathType Container) {
    Copy-Item -Recurse -Force (Join-Path $env:ONYX_PAYLOAD '*') $dest   # unzipped Install-Onyx.cmd folder
} else {
    Expand-Archive -Force $env:ONYX_PAYLOAD $dest                         # Onyx-Setup.exe's built-in zip
}
# Files from a downloaded zip are marked "from the internet"; clear that so Onyx.exe starts without prompts.
Get-ChildItem $dest -Recurse -File | Unblock-File

Write-Host 'Adding shortcuts...'
$shell = New-Object -ComObject WScript.Shell
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
foreach ($dir in @([Environment]::GetFolderPath('Desktop'), $startMenu)) {
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $dir 'TP.lnk')
    $link = $shell.CreateShortcut((Join-Path $dir 'Onyx.lnk'))
    $link.TargetPath = Join-Path $dest 'Onyx.exe'
    $link.WorkingDirectory = $dest
    $link.IconLocation = (Join-Path $dest 'ui\icon.ico') + ',0'
    $link.Description = 'Onyx private browser'
    $link.Save()
}
# TP's old program files. Its profile (%LOCALAPPDATA%\TP) is moved by Onyx itself on first start;
# a 'profile' folder in here is the even older TP Lite profile, which stays untouched.
if (Test-Path $oldDest) {
    Get-ChildItem $oldDest | Where-Object { $_.Name -ne 'profile' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    if (-not (Get-ChildItem $oldDest)) { Remove-Item -Force $oldDest }
}

Write-Host "Done. Onyx is installed in $dest"
Start-Process (Join-Path $dest 'Onyx.exe')
