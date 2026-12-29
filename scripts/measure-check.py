"""分别启动发布版 measure_check，在新目录保留输入、输出、明细和汇总。"""

import argparse
import hashlib
import json
import statistics
import subprocess
from pathlib import Path
from zipfile import ZipFile, ZipInfo

TYPES = """<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"""
RELS = """<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""


def run(text):
    return f'<w:r><w:t xml:space="preserve">{text}</w:t></w:r>'


def document(path, paragraphs, numbered, namespaces="", local=""):
    ref = ("[1] " if numbered else "") + "Marsh, A. (2020). A fictional experiment. Lab Review."
    body = "".join(f"<w:p{local}>{p}</w:p>" for p in (*paragraphs, run("References"), run(ref)))
    xml = (f'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"{namespaces}>'
           f'<w:body>{body}<w:sectPr/></w:body></w:document>')
    with ZipFile(path, "x") as archive:
        for name, value in (("[Content_Types].xml", TYPES), ("_rels/.rels", RELS), ("word/document.xml", xml)):
            archive.writestr(ZipInfo(name), value)


def fixtures(folder, sizes):
    sentence = "This case fits [1]."
    superscript = (run("This case fits ") + '<w:r><w:rPr><w:vertAlign w:val="superscript"/>'
                   '</w:rPr><w:t>1</w:t></w:r>' + run("."))
    for n in sizes:
        for name, body, count in (
            ("dense", [run(sentence * n)], n),
            ("split", [run(sentence * 10)] * (n // 10), n),
            ("sparse", [run(sentence * 4 + sentence.replace("[1]", "few") * (n - 4))], 4),
        ):
            path = folder / f"{name}-{n}.docx"
            document(path, body, True)
            yield path.stem, path, "auto", (len(body), count, len(sentence) * n)
    author = "This case fits (Marsh, 2020)."
    for name, body, count, size in (
        ("ordinary", [run(author)] * 60, 60, len(author) * 60),
        ("superscript", [superscript * 300], 300, len("This case fits 1.") * 300),
    ):
        path = folder / f"{name}.docx"
        document(path, body, name == "superscript")
        yield name, path, "superscript" if name == "superscript" else "auto", (len(body), count, size)


def scope_fixtures(folder):
    namespaces = "".join(f' xmlns:s{i}="urn:base:{i}"' for i in range(32))
    sentence = "This case fits [1]."
    for name, declaration in (("inherited", ""), ("rebound", ' xmlns:s0="urn:local"')):
        path = folder / f"{name}.docx"
        body = [run(sentence)] * 400
        document(path, body, True, namespaces, declaration)
        yield name, path, "auto", (len(body), len(body), len(sentence) * len(body))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def outputs(folder):
    with ZipFile(folder / "highlight.docx") as archive:
        parts = [(item.filename, hashlib.sha256(archive.read(item)).hexdigest()) for item in archive.infolist()]
    return digest(folder / "report.csv"), sorted(parts)


def measure(programs, folder, case, rounds):
    name, source, mode, expected = case
    before = (digest(source), source.stat().st_mtime_ns)
    data = {key: [] for key in programs}
    truth = None
    for rnd in range(rounds + 1):
        order = list(programs)
        if rnd % 2 == 0:
            order.reverse()
        for key in order:
            dest = folder / f"{name}-{rnd}-{key}"
            record = json.loads(subprocess.check_output([programs[key], source, mode, dest]))
            counts = record["counts"]
            peaks = [record["peak"][key] for key in ("start", "check", "csv", "total")]
            if peaks[0] is not None and peaks != sorted(peaks):
                raise ValueError(f"{name} 峰值记录异常")
            if expected:
                p, n, size = expected
                wanted = dict(body=p, citations=n, matched=n, references=1, highlighted=n, skipped=0,
                              text_bytes=size, cited_paragraphs=p)
                if counts != wanted:
                    raise ValueError((name, counts, wanted))
            evidence = (counts, outputs(dest))
            if truth is None:
                truth = evidence
            if evidence != truth:
                raise ValueError(f"{name} 第 {rnd} 轮 {key} 核查或导出不一致")
            data[key].append(record)
    if before != (digest(source), source.stat().st_mtime_ns):
        raise ValueError(f"{name} 输入已改变")
    return dict(input_sha256=before[0], input_bytes=source.stat().st_size,
                counts=truth[0], output_hashes=truth[1], runs=data)


def summary(records):
    result = {}
    for group in ("ms", "peak"):
        for key in records[0][group]:
            values = [r[group][key] for r in records[1:]]
            if values[0] is not None:
                result[f"{group}_{key}"] = [min(values), statistics.median(values), max(values)]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="新建目录")
    parser.add_argument("program", type=Path, help="发布版 measure_check 路径")
    parser.add_argument("--compare", type=Path, help="另一版本的 measure_check 路径")
    parser.add_argument("--sizes", type=int, nargs="+", default=[500, 1000, 2000])
    parser.add_argument("--rounds", type=int, default=6)
    args = parser.parse_args()
    if args.rounds < 1 or len(set(args.sizes)) != len(args.sizes) or any(n < 10 or n % 10 for n in args.sizes):
        parser.error("轮数应为正数，规模应为互不相同的正的 10 的倍数")
    programs = {"a": args.program.resolve()}
    if args.compare:
        programs["b"] = args.compare.resolve()
    dest = args.folder.resolve()
    dest.mkdir()
    inputs = [*fixtures(dest, args.sizes), *scope_fixtures(dest)]
    result = {"program_sha256": {key: digest(path) for key, path in programs.items()}, "cases": {}}
    for case in inputs:
        name = case[0]
        data = measure(programs, dest, case, args.rounds)
        data["summary"] = {key: summary(runs) for key, runs in data["runs"].items()}
        result["cases"][name] = data
        print(name, data["counts"]["citations"], "check (ms)",
              *(round(row["ms_check"][1], 2) for row in data["summary"].values()), flush=True)
    (dest / "measure.json").write_text(json.dumps(result, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
