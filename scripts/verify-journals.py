"""在项目根目录使用 Pandoc 与发布版核查 24 种期刊的文末正反例。"""
import csv
import hashlib
import json
import subprocess
import zipfile
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from pathlib import Path

EXE = Path("引文助手.exe").resolve()
OUT = Path("verification") / datetime.now().strftime("journals-%Y%m%d-%H%M%S-%f")


def stamp(path):
    return path.stat().st_mtime_ns, hashlib.sha256(path.read_bytes()).digest()


def check(name, numeric, example):
    text = (example.replace("市场定价", "融资约束").replace("示例学报", "样例学报")
            .replace("张三", "周明").replace("2021", "2017").replace("42", "21").replace("58", "36"))
    citation = "[1]" if numeric else ("(周明, 2017)" if name == "会计研究" else "（周明,2017）")
    changed = (text.replace("融资约束", "《融资约束》").replace("《《融资约束》》", "融资约束")
               .replace("“《融资约束》”", "《融资约束》"))
    counts = []
    for label, entry in [("规范", text), ("差异", changed)]:
        source = OUT / f"{name}-{label}.docx"
        report = source.with_suffix(".csv")
        subprocess.run(
            ["pandoc", "-f", "markdown-smart", "-t", "docx", "-o", source],
            input=f"文中引文{citation}。\n\n参考文献\n\n{entry}\n", encoding="utf-8", check=True,
        )
        before = stamp(source)
        proc = subprocess.run(
            [EXE, "--check", source, "--report", report, "--csl", "zh:" + name],
            capture_output=True, encoding="utf-8",
        )
        if stamp(source) != before:
            raise RuntimeError(f"源文稿发生变动 {source}")
        if proc.returncode not in (0, 1):
            raise RuntimeError(f"{name} 核查未完成 {proc.stderr}")
        with report.open(encoding="utf-8-sig", newline="") as stream:
            states = [row["本地核查状态"] for row in csv.DictReader(stream)]
        counts.extend([states.count("已匹配"), states.count("文末格式")])
    return [name, *counts, counts == [1, 0, 1, 1]]


def main():
    examples = json.loads(Path("assets/csl/journals.json").read_text(encoding="utf-8"))
    if len(examples) != 24:
        raise ValueError("请核对期刊样例数量")
    OUT.mkdir(parents=True)
    with zipfile.ZipFile("assets/csl/catalog.zip") as archive:
        catalog = json.loads(archive.read("catalog.json"))
    profiles = {
        e["key"]: catalog["profiles"][e["profile"]]["numeric"]
        for e in catalog["entries"] if e["profile"] is not None
    }
    with ThreadPoolExecutor(max_workers=3) as pool:
        jobs = [pool.submit(check, n, profiles["zh:" + n], sample) for n, (_, sample) in examples.items()]
        cases = [job.result() for job in jobs]
    summary = OUT / "24种中文期刊文末核查验收.csv"
    with summary.open("x", encoding="utf-8-sig", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["样式", "规范稿匹配数", "规范稿文末提示数", "差异稿匹配数", "差异稿文末提示数", "通过"])
        writer.writerows(cases)
    print(summary)
    failed = [row[0] for row in cases if not row[-1]]
    if failed:
        raise RuntimeError(f"未达到预期 {failed}")
    print(f"{len(cases)} 种期刊文末正反例通过，源文稿未变")


if __name__ == "__main__":
    main()
