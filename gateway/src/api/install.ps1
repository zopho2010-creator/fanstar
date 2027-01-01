# 繁星 电脑端安装脚本。再运行一次就是更新；只装给当前 Windows 用户，不需要管理员。
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
    $origin = '{{origin}}'
    $sums = @{ {{sums}} }
    $root = Join-Path $env:LOCALAPPDATA 'fan-host'
    $bin = Join-Path $root 'bin'
    $adapters = Join-Path $bin 'adapters'
    $new = Join-Path $root 'new'

    Write-Host '正在下载繁星电脑端…'
    if (Test-Path -LiteralPath $new) { Remove-Item -LiteralPath $new -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $new, $bin, $adapters | Out-Null
    foreach ($name in $sums.Keys) {
        $file = Join-Path $new $name
        Invoke-WebRequest -UseBasicParsing -Uri "$origin/install/$name" -OutFile $file
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $sums[$name]) { throw "$name 下载不完整，请重新运行" }
    }

    # 旧的先停下。只停这个文件夹里的，别的程序不碰。
    foreach ($name in 'fan-watch', 'fan-host') {
        Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $bin "$name.exe") } | ForEach-Object { Stop-Process -InputObject $_ -Force; $_.WaitForExit(10000) | Out-Null }
    }
    foreach ($name in 'fan-host.exe', 'fan-watch.exe') { Move-Item -LiteralPath (Join-Path $new $name) -Destination (Join-Path $bin $name) -Force }

    # 有的程序要通过一个 Node 小程序来连接，版本由锁定文件固定，从 npm 官方下载。
    $npm = Get-Command npm.cmd -ErrorAction SilentlyContinue
    $lock = Join-Path $adapters 'package-lock.json'
    $same = (Test-Path -LiteralPath (Join-Path $adapters 'ready')) -and (Test-Path -LiteralPath $lock) -and ((Get-FileHash -LiteralPath $lock -Algorithm SHA256).Hash -eq $sums['package-lock.json'])
    if ($npm -and -not $same) {
        Write-Host '正在安装连接程序…'
        Remove-Item -LiteralPath (Join-Path $adapters 'ready') -ErrorAction SilentlyContinue
        foreach ($name in 'package.json', 'package-lock.json') { Copy-Item -LiteralPath (Join-Path $new $name) -Destination $adapters -Force }
        Push-Location -LiteralPath $adapters
        try {
            $ErrorActionPreference = 'Continue'
            & $npm.Source ci --omit=dev --omit=optional --ignore-scripts --no-audit --no-fund --loglevel=error 2>&1 | Out-Null
            $ErrorActionPreference = 'Stop'
            if ($LASTEXITCODE -eq 0) { New-Item -ItemType File -Force -Path (Join-Path $adapters 'ready') | Out-Null } else { Write-Host '连接程序没有装好，部分程序暂时不能用。联网后再运行一次就行。' }
        } finally { Pop-Location }
    }
    Remove-Item -LiteralPath $new -Recurse -Force

    & (Join-Path $bin 'fan-host.exe') pair --server $origin
    if ($LASTEXITCODE -ne 0) { throw '没有接好，请重新运行' }
    $watch = Join-Path $bin 'fan-watch.exe'
    # 装过 Windows 客户端的，自动启动和卸载都归它管。
    if ('fanstar.exe', 'fanxing.exe' | Where-Object { Test-Path -LiteralPath (Join-Path $bin $_) }) { Start-Process -FilePath $watch; Write-Host '已经在后台运行，这个窗口可以关掉。'; return }

    # 登录 Windows 时自动运行，没有窗口；在“设置 → 应用”里可以卸载。
    Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'fan-host' -Value ('"' + $watch + '"')
    $remove = Join-Path $root 'uninstall.ps1'
    $text = @'
# 卸载繁星电脑端。Bot 的工作文件夹（bots）留着，不要了请自己删除。
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$bin = Join-Path $root 'bin'
foreach ($name in 'fan-watch', 'fan-host') {
    Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $bin "$name.exe") } | ForEach-Object { Stop-Process -InputObject $_ -Force; $_.WaitForExit(10000) | Out-Null }
}
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'fan-host' -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $bin -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\fan-host' -Recurse -Force -ErrorAction SilentlyContinue
'@
    [IO.File]::WriteAllText($remove, $text, (New-Object Text.UTF8Encoding $true))
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\fan-host'
    New-Item -Path $entry -Force | Out-Null
    foreach ($pair in @{ DisplayName = '繁星 电脑端'; Publisher = '繁星'; InstallLocation = $root; UninstallString = ('powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + $remove + '"') }.GetEnumerator()) {
        New-ItemProperty -Path $entry -Name $pair.Key -Value $pair.Value -Force | Out-Null
    }
    foreach ($name in 'NoModify', 'NoRepair') { New-ItemProperty -Path $entry -Name $name -Value 1 -PropertyType DWord -Force | Out-Null }
    Start-Process -FilePath $watch
    Write-Host '已经在后台运行，这个窗口可以关掉。'
}
