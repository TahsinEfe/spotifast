$ErrorActionPreference = 'Continue'
$since = (Get-Date).AddHours(-2)
& {
    "Windows: $([Environment]::OSVersion.Version)  CPU: $env:PROCESSOR_ARCHITECTURE"
    '--- Test package'
    Get-AppxPackage Spotifast.WidgetTest | Format-List PackageFullName, Status, InstallLocation, IsDevelopmentMode
    '--- Widgets versions'
    Get-AppxPackage *WebExperience* | Format-List Name, Version
    Get-AppxPackage *WidgetsPlatform* | Format-List Name, Version
    '--- Widget log'
    if (Test-Path "$env:TEMP\spotifast-widget-test.log") { Get-Content "$env:TEMP\spotifast-widget-test.log" } else { 'none: Windows never started the widget program' }
    '--- Program and COM errors'
    foreach ($log in 'Application', 'System', 'Microsoft-Windows-AppXDeploymentServer/Operational') {
        Get-WinEvent -FilterHashtable @{ LogName = $log; StartTime = $since } -ErrorAction SilentlyContinue |
            Where-Object { $_.Message -match 'spotifast|1D0C2B7E' } |
            Select-Object -First 6 TimeCreated, ProviderName, LevelDisplayName, Message | Format-List
    }
} | Out-String -Width 300 | Tee-Object -Variable report
$report | Set-Content "$PSScriptRoot\report.txt" -Encoding UTF8
$report | Set-Clipboard
Write-Host 'Copied. Paste it into the chat (also saved as report.txt).' -ForegroundColor Green
