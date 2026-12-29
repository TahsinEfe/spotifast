$ErrorActionPreference = 'Stop'
try {
    Get-AppxPackage -Name 'Spotifast.WidgetTest' | Remove-AppxPackage
    Remove-Item "$env:TEMP\spotifast-widget-test.log" -ErrorAction SilentlyContinue
    Write-Host 'Removed. You can delete this folder and turn Developer Mode off.' -ForegroundColor Green
} catch {
    Write-Host "Not removed: $_" -ForegroundColor Red
}
