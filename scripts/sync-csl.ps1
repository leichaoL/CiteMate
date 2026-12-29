# 在项目根目录、VS 开发者 PowerShell 中运行。日常构建直接使用已提交的索引。
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$folder = (New-Item -ItemType Directory -Force -Path '.\target\csl-catalog').FullName
$sources = @(
    @('zotero-chinese','5296c389844ff7486c0ab7d206852333f7a04a31','A0E0A3D7A6765B9CB6E455F7E04434F4B1585CE8459350AC3FEA0719ACF61D7A'),
    @('citation-style-language','01ac3bc2cc2f068fdd0c746fcea4ed8cbe937d0f','E9B8749CD5EE9358BAF9571949DA24335550465DD2AAF3FE2884D74A71F99BCD')
)
$files = foreach ($source in $sources) {
    $owner, $rev, $digest = $source
    $archive = Join-Path $folder "$owner-$rev.zip"
    if (-not (Test-Path -LiteralPath $archive)) {
        if ($Offline) { throw "缺少离线存档 $archive" }
        Invoke-WebRequest -Uri "https://codeload.github.com/$owner/styles/zip/$rev" -OutFile $archive
    }
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $digest) {
        throw "存档校验失败，请核对 $owner 的来源及版本。"
    }
    $archive
}
cargo run --offline --locked --example build_csl -- @files '.\assets\csl\catalog.zip'
if ($LASTEXITCODE -ne 0) { throw "样式索引构建失败，退出码 $LASTEXITCODE" }
