# PowerShell 7 和 Pandoc。每份文稿的预期引用按正文段落和对应篇名校验。
param(
    [string]$Exe = '.\引文助手.exe',
    [switch]$CheckStyle,
    [ValidateRange(1, 600)][int]$Entries = 400,
    [string]$OutputDir = (Join-Path '.\verification' ('csl-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff')))
)
$ErrorActionPreference = 'Stop'
$OutputEncoding = [System.Text.Encoding]::UTF8
$program = (Get-Item -LiteralPath $Exe).FullName
$folder = (New-Item -ItemType Directory -Path $OutputDir).FullName
$styles = @{
    apa = 'apa.csl'
    journals = @('journal-of-finance', 'the-quarterly-journal-of-economics', 'nature', 'science', 'ieee')
    gb = 'china-national-standard-gb-t-7714-2015-author-date.csl'
    num = 'china-national-standard-gb-t-7714-2015-numeric.csl'
}
foreach ($journal in $styles.journals) { $styles[$journal] = "$journal.csl" }
$references = @'
---
reference-section-title: References
references:
- id: A
  type: article-journal
  title: Alpha
  author: [{family: Smith, given: John}, {family: Jones, given: Mary}, {family: Lee, given: Li}]
  issued: {date-parts: [[2020]]}
- id: B
  type: article-journal
  title: Beta
  author: [{family: Smith, given: John}, {family: Brown, given: Bob}, {family: Wong, given: James}]
  issued: {date-parts: [[2020]]}
- id: C
  type: article-journal
  title: Gamma
  author: [{family: Smith, given: John}, {family: Jones, given: Mary}, {family: Lee, given: Li}]
  issued: {date-parts: [[2020]]}
- id: D
  type: article-journal
  title: 丁文
  author: [{literal: 张三}, {literal: 李四}]
  issued: {date-parts: [[2020]]}
- id: E
  type: article-journal
  title: 戊文
  author: [{literal: 张三}, {literal: 王五}]
  issued: {date-parts: [[2020]]}
---
'@
$script:count = 0
function Test-CslDocument([string]$Style, [string]$Name, [string]$Source, [string[]]$Expected) {
    $csl = Join-Path "$PSScriptRoot\..\assets\csl" $styles[$Style]
    $prefix = Join-Path $folder $Name
    $Source | & pandoc --from=markdown --to=docx --citeproc --csl $csl --output "$prefix.docx"
    if ($LASTEXITCODE -ne 0) { throw "$Name 生成失败" }
    $hash = (Get-FileHash -LiteralPath "$prefix.docx").Hash
    $stamp = (Get-Item -LiteralPath "$prefix.docx").LastWriteTimeUtc.Ticks
    $options = @()
    if ($CheckStyle) { $options = @('--csl', $csl) }
    & $program --check "$prefix.docx" --report "$prefix.csv" @options | Out-Null
    $code = $LASTEXITCODE
    if ($hash -ne (Get-FileHash -LiteralPath "$prefix.docx").Hash -or
        $stamp -ne (Get-Item -LiteralPath "$prefix.docx").LastWriteTimeUtc.Ticks) { throw "$Name 原稿被改动" }
    if ($code -gt 1) { throw "$Name 核查失败" }
    $rows = Import-Csv -LiteralPath "$prefix.csv"
    if ($CheckStyle -and 'CSL 规范' -notin $rows.本地核查状态) { throw "$Name 缺少样式核查结果" }
    $errors = @($rows | Where-Object { $_.'严重性' -eq '错误' })
    if ($code -ne 0 -or $errors.Count) { throw "$Name 出现 $($errors.Count) 项错误，详见 $prefix.csv" }
    $seen = @($rows | Where-Object { $_.'类别' -eq '文内引文' } | ForEach-Object {
        if ($_.本地核查状态 -ne '已匹配' -or $_.'关联参考文献/候选条目' -notmatch 'Alpha|Beta|Gamma|丁文|戊文|Sample[0-9]{4}') {
            throw "$Name 引文关联错误 $($_.核查对象)"
        }
        ($_.段落ID -replace '^段落 ', '') + '/' + $Matches[0]
    })
    if ($seen.Count -ne $Expected.Count -or (Compare-Object $Expected $seen)) {
        throw "$Name 预期 $($Expected.Count) 次，实际 $($seen.Count) 次，段落与篇名对应有差异。详见 $prefix.csv"
    }
    $script:count += $seen.Count
    Write-Host "$Name 通过 $($seen.Count) 次"
}
$cases = @(
    @('apa', '[@A]', 'Alpha'),
    @('apa', '[@A] / [@B]', 'Alpha,Beta'),
    @('apa', '[@A] / [@C]', 'Alpha,Gamma'),
    @('apa', '[@A; @C]', 'Alpha,Gamma'),
    @('apa', '@A', 'Alpha'),
    @('gb', '[@D]', '丁文'),
    @('gb', '[@D] / [@E]', '丁文,戊文'),
    @('gb', '[@D; @E]', '丁文,戊文'),
    @('gb', '@D', '丁文'),
    @('num', '[@A]', 'Alpha'),
    @('num', '[@C] / [@A]', 'Gamma,Alpha'),
    @('num', '[@A; @B; @C]', 'Alpha,Beta,Gamma'),
    @('num', '[@C] / [@A; @B; @C]', 'Gamma,Gamma,Alpha,Beta')
)
$caseNumber = 0
foreach ($case in $cases) {
    $style, $body, $titles = $case
    $caseNumber++
    $expected = $titles.Split(',') | ForEach-Object { "1/$_" }
    Test-CslDocument $style "$style-$caseNumber" "$references`n`n$body" $expected
}

if ($CheckStyle) {
    foreach ($journal in $styles.journals) {
        Test-CslDocument $journal $journal "$references`n`n[@A]" @("1/Alpha")
    }
}
foreach ($style in 'apa', 'gb', 'num') {
    $source = [System.Text.StringBuilder]::new("---`nreference-section-title: References`nreferences:`n")
    $expected = [System.Collections.Generic.List[string]]::new()
    for ($i=0; $i -lt $Entries; $i++) {
        $title = 'Sample{0:D4}' -f $i
        $year = 1980 + $i % 44
        $first = [int][Math]::Floor($i/26)
        $last = $i % 26
        if ($style -eq 'gb') {
            $name = '张' + [char](0x6600+$first) + [char](0x6600+$last)
            $authors = @("{literal: $name}", '{literal: 李四}', '{literal: 王五}', '{literal: 赵六}')
        } else {
            $name = 'Mora' + [char](97+$first) + [char](97+$last)
            $authors = @("{family: $name, given: Ana}", '{family: Smith, given: John}', '{family: Lee, given: Min}', '{family: Wong, given: Jean}')
        }
        $names = $authors[0..($i%4)] -join ', '
        [void]$source.AppendLine("- id: R$i`n  type: article-journal`n  title: $title`n  author: [$names]`n  issued: {date-parts: [[$year]]}")
    }
    [void]$source.AppendLine("---`n")
    for ($i=0; $i -lt $Entries; $i++) {
        $cite = if ($style -eq 'num' -or $i%3 -eq 0) { "[@R$i]" } else { "@R$i" }
        [void]$source.AppendLine("$cite`n")
        $expected.Add(('{0}/Sample{1:D4}' -f ($i+1),$i))
    }
    for ($i=0; $i -lt $Entries; $i+=3) {
        $end = [Math]::Min($i+2, $Entries-1)
        $paragraph = $Entries + 1 + [int]($i/3)
        $items = foreach ($j in $i..$end) {
            $expected.Add(('{0}/Sample{1:D4}' -f $paragraph,$j))
            "@R$j"
        }
        [void]$source.AppendLine("[$($items -join '; ')]`n")
    }
    [void]$source.AppendLine('The sample (Q1 2022) covers a quarter. 区间[4,20]内为正常值。')
    Test-CslDocument $style "bulk-$style" $source.ToString() $expected.ToArray()
}
Write-Host "共 $script:count 次引文，材料保存在 $folder"
