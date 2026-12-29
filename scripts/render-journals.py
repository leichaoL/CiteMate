"""用已缓存的中文 CSL 和 Pandoc 排版虚构期刊条目，日常使用无需 Python 或 Pandoc。"""
import json
import subprocess
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile
from zlib import crc32

REV = "5296c389844ff7486c0ab7d206852333f7a04a31"
JOURNALS = [
    "金融研究",
    "管理世界",
    "经济研究",
    "会计研究",
    "经济学（季刊）",
    "中国工业经济",
    "世界经济",
    "财经研究",
    "中国农村经济",
    "中国行政管理",
    "产业经济研究",
    "人口研究",
    "农业技术经济",
    "南开经济研究",
    "国际金融研究",
    "管理评论",
    "经济理论与经济管理",
    "经济管理",
    "财贸经济",
    "金融评论",
    "社会学研究",
    "生态学报",
    "计算机学报",
    "心理科学进展",
]
SOURCE = """---
lang: zh-CN
references:
- id: probe
  type: article-journal
  title: 市场定价
  author:
    - literal: 张三
  issued:
    date-parts: [[2021]]
  language: zh-CN
  container-title: 示例学报
  volume: 16
  issue: 3
  page: '42-58'
---

[@probe]
"""
NS = "http://purl.org/net/xbiblio/csl"
ET.register_namespace("", NS)


def render(xml, path):
    root = ET.fromstring(xml)
    # Pandoc 使用单一布局，取中文或默认分支，原始文件保持不变。
    for section in ("citation", "bibliography"):
        block = root.find("{*}" + section)
        layouts = block.findall("{*}layout")
        choose = next((n for n in layouts if "zh" in n.get("locale", "")), None)
        if choose is None:
            choose = next(n for n in layouts if "locale" not in n.attrib)
        for item in layouts:
            if item is not choose:
                block.remove(item)
        choose.attrib.pop("locale", None)
    ET.ElementTree(root).write(path, encoding="utf-8", xml_declaration=True)
    result = subprocess.run(
        ["pandoc", "-f", "markdown", "-t", "plain", "--wrap=none", "--citeproc", "--csl", str(path)],
        input=SOURCE, text=True, encoding="utf-8", capture_output=True, check=True,
    )
    reference = " ".join(result.stdout.strip().split("\n\n")[-1].split())
    # Pandoc 单布局会丢失双语样式的连接符，按原 CSL 的中文或通用词条复核。
    separators = {
        locale.get("{http://www.w3.org/XML/1998/namespace}lang", ""): term.text
        for locale in root.findall("{*}locale")
        for term in locale.findall('.//{*}term[@name="page-range-delimiter"]')
    }
    separator = separators.get("zh", separators.get(""))
    if separator and "42" in reference:
        reference = reference.replace("42–58", f"42{separator}58")
    for marker in ("张三", "市场定价", "示例学报", "2021"):
        if marker not in reference:
            raise ValueError(f"{path.stem} 样例缺少 {marker}，原文为 {reference}")
    return reference


def main():
    cache = Path("target/csl-catalog")
    folder = cache / "probes"
    folder.mkdir(exist_ok=True)
    data = {}
    with ZipFile(cache / f"zotero-chinese-{REV}.zip") as archive:
        paths = {Path(p).stem: p for p in archive.namelist() if "/src/" in p and p.endswith(".csl")}
        for name in JOURNALS:
            xml = archive.read(paths[name]).decode("utf-8-sig").replace("\r\n", "\n")
            example = render(xml, folder / f"{name}.csl")
            data[name] = [crc32(xml.encode()), example]
    output = Path("assets/csl/journals.json")
    output.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"已生成 {len(data)} 个中文期刊样例")


if __name__ == "__main__":
    main()
