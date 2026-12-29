$ErrorActionPreference = 'Stop'
try {
    $build = [Environment]::OSVersion.Version.Build
    if ($build -lt 22000) { throw "This needs Windows 11. This PC reports build $build." }
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw "This test is for Intel and AMD PCs. This PC reports $env:PROCESSOR_ARCHITECTURE." }
    $unlock = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue
    if ($unlock.AllowDevelopmentWithoutDevLicense -ne 1) { throw 'Developer Mode is off. Turn it on in Windows Settings (search for "Developer"), then run this again.' }

    Get-ChildItem $PSScriptRoot -Recurse -File | Unblock-File
    Add-AppxPackage -Register "$PSScriptRoot\package\AppxManifest.xml" -ExternalLocation "$PSScriptRoot\app" -ForceApplicationShutdown
    $package = Get-AppxPackage -Name 'Spotifast.WidgetTest'
    if (!$package) { throw 'Windows reported no error, but the package is not registered.' }
    Write-Host "Installed: $($package.PackageFullName)" -ForegroundColor Green
    Write-Host 'Start Spotifast and play a song.'
    Write-Host 'Press Win+W, choose + (Add widgets) and look for the four Spotifast widgets.'
} catch {
    Write-Host "Not installed: $_" -ForegroundColor Red
}
