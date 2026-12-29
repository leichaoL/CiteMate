#Requires -Version 7.3
# 在编译时将本机目录换成固定标识。检查已有文件时仅扫描字节。
[CmdletBinding(DefaultParameterSetName = 'Build')]
param(
    [Parameter(ParameterSetName = 'Inspect')][ValidateNotNullOrEmpty()][string]$Inspect,
    [Parameter(ParameterSetName = 'Build')][ValidateNotNullOrEmpty()][string]$TargetDir = 'target'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

$prefixes = [ordered]@{
    profile = $env:USERPROFILE
    cargo = $(if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' })
    rustup = $(if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' })
    temp = $env:TEMP
    tmp = $env:TMP
    citemate = $root
    build = [IO.Path]::GetFullPath($TargetDir, $root)
}
$paths = [ordered]@{}
foreach ($item in $prefixes.GetEnumerator()) {
    if ($item.Value) {
        $path = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($item.Value))
        $paths[$path] = $item.Key
    }
}

if ($PSCmdlet.ParameterSetName -eq 'Build') {
    # 将编译选项追加到仓库原有的静态 CRT 配置。
    $maps = @($paths.Keys | Sort-Object Length | ForEach-Object { "$_=$($paths[$_])" })
    $argsRust = @($maps | ForEach-Object { "--remap-path-prefix=$_" })
    $config = 'target.x86_64-pc-windows-msvc.rustflags=' + (ConvertTo-Json -InputObject $argsRust -Compress)
    # Rust 使用最后匹配的映射，MSVC 使用第一条。两者都优先替换更具体的目录。
    [array]::Reverse($maps)
    $argsCl = $maps | ForEach-Object { '"/pathmap:' + $_ + '"' }
    $oldCl = $env:CL
    Push-Location -LiteralPath $root
    try {
        $env:CL = "$oldCl /experimental:deterministic $($argsCl -join ' ')"
        & cargo build --locked --release --bin citemate --target-dir $TargetDir --config $config
        if ($LASTEXITCODE) { throw '发布构建失败。' }
    } finally {
        $env:CL = $oldCl
        Pop-Location
    }
    $Inspect = Join-Path $prefixes.build 'release\citemate.exe'
}

$file = Get-Item -LiteralPath $Inspect
$bytes = [IO.File]::ReadAllBytes($file.FullName)
# 宽字符串可能从奇数字节偏移开始。
foreach ($view in 'UTF8','UTF16LE','UTF16LE+1') {
    $encoding = if ($view -eq 'UTF8') { [Text.Encoding]::UTF8 } else { [Text.Encoding]::Unicode }
    $offset = [int]($view -eq 'UTF16LE+1')
    $text = $encoding.GetString($bytes, $offset, $bytes.Length - $offset).Replace('/','\').Replace('\\','\')
    foreach ($path in $paths.Keys) {
        if ($text.Contains($path, [StringComparison]::OrdinalIgnoreCase)) {
            throw "文件保留了本机路径（$($paths[$path])，$view）。"
        }
    }
}
$hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
Write-Host "本机路径检查通过。SHA-256 $hash"
