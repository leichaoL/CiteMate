"""按核查目录的版本打包完整 CSL、citeproc-js 和语言文件，仅开发时运行。"""
import base64
import hashlib
import json
import re
from pathlib import Path
import tarfile
import zstandard
from xml.etree import ElementTree
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

CACHE = Path("target/csl-catalog")
DEST = Path("assets/csl")
LOCALES = "3d449eb4123edceeb380795f1e6137e6026801da"
PROCESSOR = "citeproc-2.4.63.tgz"


def write(out, name, data):
    out.writestr(ZipInfo(name), data, compress_type=ZIP_DEFLATED, compresslevel=9)


BLOCK_BYTES = 1 << 20


def style_order(item):
    # 将同来源、同制式、宏名称序列相似的样式分到邻近位置，原文保持逐字节不变。
    key, xml = item
    category = re.search(rb'<category\s+citation-format="([^"]+)"', xml)
    macros = re.findall(rb'<macro\s+name="([^"]+)"', xml.partition(b"</info>")[2])
    return key.split(":", 1)[0], category[1] if category else b"", macros, key


def write_blocks(out, originals):
    compressor = zstandard.ZstdCompressor(level=19)
    index = {}
    block = bytearray()
    number = 0
    for key, xml in sorted(originals.items(), key=style_order):
        if len(xml) > BLOCK_BYTES:
            raise ValueError(f"{key} 超出样式块大小")
        if len(block) + len(xml) > BLOCK_BYTES:
            out.writestr(ZipInfo(f"blocks/{number}.zst"), compressor.compress(block))
            number += 1
            block.clear()
        index[key] = [number, len(block), len(xml)]
        block.extend(xml)
    out.writestr(ZipInfo(f"blocks/{number}.zst"), compressor.compress(block))
    write(out, "styles.json", json.dumps(index, ensure_ascii=False, separators=(",", ":")))


def verify(path, originals, languages):
    with ZipFile(path) as archive:
        index = json.loads(archive.read("styles.json"))
        if index.keys() != originals.keys() or json.loads(archive.read("languages.json")) != languages:
            raise ValueError("样式或语言索引不完整")
        previous = None
        for key, (number, start, size) in index.items():
            if previous != number:
                block = zstandard.ZstdDecompressor().decompress(archive.read(f"blocks/{number}.zst"))
                previous = number
            if block[start:start + size] != originals[key]:
                raise ValueError(f"{key} 和源文件不同")


def styles():
    with ZipFile(DEST / "catalog.zip") as index:
        catalog = json.loads(index.read("catalog.json"))
    originals = {}
    with ZipFile(DEST / "styles.zip", "w") as out:
        languages = {}
        for rev, tag, repo in zip(catalog["sources"], ("zh", "intl"),
                                  ("zotero-chinese", "citation-style-language"), strict=True):
            with ZipFile(CACHE / f"{repo}-{rev}.zip") as src:
                for entry in catalog["entries"]:
                    if not entry["key"].startswith(tag + ":") or entry["profile"] is None:
                        continue
                    xml = src.read(f"styles-{rev}/" + entry["path"])
                    if entry["parent"] is None:
                        originals[entry["key"]] = xml
                    elif locale := ElementTree.fromstring(xml).get("default-locale"):
                        languages[entry["key"]] = locale
        write_blocks(out, originals)
        write(out, "languages.json", json.dumps(languages, sort_keys=True))
    verify(DEST / "styles.zip", originals, languages)


def processor():
    pkg = CACHE / PROCESSOR
    locales = CACHE / f"locales-{LOCALES}.zip"
    integrity = "68F95Bp4UbgZU/DBUGQn0qV3HDZLCdI9+Bb2ByrTaNJDL5VEm9LqaiNaxljsvoaExSLEXe1/r6n2Z06SCzW3/Q=="
    if hashlib.sha512(pkg.read_bytes()).digest() != base64.b64decode(integrity):
        raise ValueError(PROCESSOR)
    if hashlib.sha256(locales.read_bytes()).hexdigest() != "51642d0f4deb1d0e5fad1f04ac7cbb91897390900ea94f7ce290ae3a9ec2bb0c":
        raise ValueError(LOCALES)
    # 该版本的附录 B 含界面署名要求，通用 CPAL 模板没有填写这一项。
    cpal = (DEST / "LICENSE-citeproc-js.txt").read_bytes()
    if hashlib.sha256(cpal).hexdigest() != "a953615139d8c767eb5e95f14215bf5c356ea23397a15137f6e119babf3fe69b":
        raise ValueError("citeproc-js 2.4.63 的 CPAL 许可与上游版本不一致")
    with ZipFile(DEST / "processor.zip", "w") as out:
        with tarfile.open(pkg) as src:
            for name in ("citeproc_commonjs.js", "LICENSE", "package.json"):
                write(out, name, src.extractfile("package/" + name).read())
        write(out, "CPAL-1.0.txt", cpal)
        write(out, "AGPL-3.0-only.txt", (CACHE / "AGPL-3.0-only.txt").read_bytes())
        with ZipFile(locales) as src:
            for path in sorted(src.namelist()):
                name = path.split("/", 1)[1]
                if name.startswith("locales-") and name.endswith(".xml"):
                    write(out, name, src.read(path))


if __name__ == "__main__":
    styles()
    processor()
