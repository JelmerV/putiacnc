$ErrorActionPreference = 'Stop'
$packages = @(Get-ChildItem -File 'PutiaCNC-*-windows-x86_64.msi')
if ($packages.Count -ne 1) { throw 'Expected exactly one PutiaCNC MSI' }

$msi = $packages[0].FullName
$appDir = Join-Path $env:ProgramFiles 'PutiaCNC'
$programs = [Environment]::GetFolderPath('CommonPrograms')
$shortcut = Join-Path $programs 'PutiaCNC\PutiaCNC.lnk'

function Invoke-Installer($operation, $logName) {
    $log = Join-Path $env:RUNNER_TEMP $logName
    $arguments = "$operation `"$msi`" /qn /norestart /L*v `"$log`""
    $process = Start-Process msiexec.exe -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        Get-Content -LiteralPath $log -Tail 35 -ErrorAction SilentlyContinue
        throw "Windows Installer $operation exited with $($process.ExitCode)"
    }
}

Invoke-Installer '/i' 'putiacnc-msi-install.log'
try {
    foreach ($name in 'PutiaCNC.exe', 'README.md', 'LICENSE', 'THIRD-PARTY-LICENSES.txt') {
        if (-not (Test-Path -LiteralPath (Join-Path $appDir $name) -PathType Leaf)) {
            throw "Installation is missing $name"
        }
    }
    if (-not (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
        throw 'Installation is missing its Start menu shortcut'
    }
} finally {
    Invoke-Installer '/x' 'putiacnc-msi-uninstall.log'
}

if ((Test-Path -LiteralPath (Join-Path $appDir 'PutiaCNC.exe')) -or
    (Test-Path -LiteralPath $shortcut)) {
    throw 'Uninstall left the executable or Start menu shortcut behind'
}
