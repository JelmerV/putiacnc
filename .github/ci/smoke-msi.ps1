$ErrorActionPreference = 'Stop'
$packages = @(Get-ChildItem -File 'PatioCNC-*-windows-x86_64.msi')
if ($packages.Count -ne 1) { throw 'Expected exactly one PatioCNC MSI' }

$msi = $packages[0].FullName
$appDir = Join-Path $env:ProgramFiles 'PatioCNC'
$programs = [Environment]::GetFolderPath('CommonPrograms')
$shortcut = Join-Path $programs 'PatioCNC\PatioCNC.lnk'

function Invoke-Installer($operation, $logName) {
    $log = Join-Path $env:RUNNER_TEMP $logName
    $arguments = "$operation `"$msi`" /qn /norestart /L*v `"$log`""
    $process = Start-Process msiexec.exe -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        Get-Content -LiteralPath $log -Tail 35 -ErrorAction SilentlyContinue
        throw "Windows Installer $operation exited with $($process.ExitCode)"
    }
}

Invoke-Installer '/i' 'patiocnc-msi-install.log'
try {
    foreach ($name in 'PatioCNC.exe', 'README.md', 'LICENSE', 'THIRD-PARTY-LICENSES.txt') {
        if (-not (Test-Path -LiteralPath (Join-Path $appDir $name) -PathType Leaf)) {
            throw "Installation is missing $name"
        }
    }
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'Installation is missing its Start menu shortcut'
    }
} finally {
    Invoke-Installer '/x' 'patiocnc-msi-uninstall.log'
}

if ((Test-Path -LiteralPath (Join-Path $appDir 'PatioCNC.exe')) -or
    (Test-Path -LiteralPath $shortcut)) {
    throw 'Uninstall left the executable or Start menu shortcut behind'
}
