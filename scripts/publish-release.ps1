#Requires -Version 7.0
# 仅发布项目的固定 Release 产物。默认不签名，选用证书时仅签署暂存副本。
[CmdletBinding()]
param(
    [switch]$VerifyOnly,
    [switch]$CheckBuildPaths,
    [switch]$RequireSignature,
    [ValidatePattern('^[0-9a-fA-F]{40}$')][string]$CertificateThumbprint,
    [uri]$TimestampUrl
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$src = Get-Item -LiteralPath (Join-Path $root 'target\release\citemate.exe')
$dst = Join-Path $root '引文助手.exe'
$folder = New-Item -ItemType Directory -Path (Join-Path $root ('verification\publish-' + [guid]::NewGuid()))
$staged = Join-Path $folder.FullName 'citemate.exe'
if ($src.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw '发布产物必须是本次构建生成的常规文件。' }
if ($TimestampUrl -and !$CertificateThumbprint) { throw '指定时间戳服务时需要明确指定签名证书。' }
$metadata = & cargo metadata --manifest-path (Join-Path $root 'Cargo.toml') --locked --offline --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) { throw '无法读取 Cargo 版本。' }
$version = ($metadata | ConvertFrom-Json).packages[0].version
$info = $src.VersionInfo
$name = [IO.Path]::GetFileNameWithoutExtension($dst)
if ($info.FileVersion -ne $version -or $info.OriginalFilename -ne (Split-Path -Leaf $dst) -or
    $info.InternalName -cne 'CiteMate' -or $info.ProductName -ne $name -or $info.FileDescription -ne $name) {
    throw '程序版本、软件名称或文件名不匹配，请重新编译 Release。'
}

$hash = (Get-FileHash -LiteralPath $src.FullName -Algorithm SHA256).Hash
Copy-Item -LiteralPath $src.FullName -Destination $staged
if ((Get-FileHash -LiteralPath $staged).Hash -ne $hash) { throw '暂存文件校验失败。' }
if ($CheckBuildPaths) { & (Join-Path $PSScriptRoot 'build-release.ps1') -Inspect $staged }
$sdk = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\mt.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (!$sdk) { throw '需要 Windows SDK 的 mt.exe 验证内嵌权限清单。' }
$manifest = Join-Path $folder.FullName 'manifest.xml'
& $sdk.FullName -nologo "-inputresource:$staged;#1" "-out:$manifest"
if ($LASTEXITCODE -ne 0) { throw '无法提取程序的 Windows 清单。' }
$requested = ([xml](Get-Content -LiteralPath $manifest -Raw)).assembly.trustInfo.security.requestedPrivileges.requestedExecutionLevel
if ($requested.level -cne 'asInvoker' -or $requested.uiAccess -cne 'false') {
    throw '权限清单不符合普通用户运行要求。'
}

if ($CertificateThumbprint) {
    if (!$TimestampUrl -or $TimestampUrl.Scheme -ne 'https') { throw '请指定可信的 HTTPS RFC 3161 时间戳服务。' }
    $signTool = Join-Path $sdk.DirectoryName 'signtool.exe'
    & $signTool sign /fd SHA256 /sha1 $CertificateThumbprint /tr $TimestampUrl.AbsoluteUri /td SHA256 $staged
    if ($LASTEXITCODE -ne 0) { throw '发布签名失败。' }
    & $signTool verify /pa /all $staged
    if ($LASTEXITCODE -ne 0) { throw '发布签名验证失败。' }
}
$signature = Get-AuthenticodeSignature -LiteralPath $staged
if ($signature.Status -eq 'NotSigned' -and !$RequireSignature -and !$CertificateThumbprint) {
    Write-Warning '这是未签名的本地构建。文件哈希只用于校验一致性，Windows 仍可能显示信誉提示。'
} elseif ($signature.Status -ne 'Valid') {
    throw "发布要求有效的数字签名，当前状态为 $($signature.Status)。"
}
if ($CertificateThumbprint -and $signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint) {
    throw '签名证书与所选证书不一致。'
}
$finalHash = (Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash
if (!$VerifyOnly) {
    if (Test-Path -LiteralPath $dst) {
        $previous = Get-Item -LiteralPath $dst
        if ($previous.LinkType -or $previous.PSIsContainer -or ($previous.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw '发布目标必须是常规文件。' }
        Copy-Item -LiteralPath $dst -Destination (Join-Path $folder.FullName 'previous.exe')
    }
    Copy-Item -LiteralPath $staged -Destination $dst -Force
    if ((Get-FileHash -LiteralPath $dst).Hash -ne $finalHash) { throw '根目录程序与发布副本不一致。' }
}
$record = [pscustomobject]@{
    Project = $info.InternalName
    File = $info.OriginalFilename
    Version = $version
    ExecutionLevel = $requested.level
    UIAccess = $requested.uiAccess
    Signature = $signature.Status.ToString()
    Thumbprint = $signature.SignerCertificate.Thumbprint
    BuildPathsChecked = $CheckBuildPaths.IsPresent
    CompiledSHA256 = $hash
    SHA256 = $finalHash
    Published = !$VerifyOnly
}
$record | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $folder.FullName 'release.json') -Encoding utf8
$record | Format-List
Write-Output $folder.FullName
