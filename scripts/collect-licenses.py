"""从已下载的 Windows 依赖中收集分发声明。升级依赖时复核授权与内嵌资源。"""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
OUTPUT = ROOT / "assets/licenses.json"


def cargo(command, *options):
    return subprocess.check_output(
        ["cargo", command, "--locked", "--offline", *options], cwd=ROOT, encoding="utf-8"
    )


def packages():
    tree = cargo("tree", "--target", TARGET, "-e", "normal", "--prefix", "none", "--format", "{p}")
    required = {tuple(line.split()[:2]) for line in tree.splitlines()}
    metadata = json.loads(cargo("metadata", "--format-version", "1", "--filter-platform", TARGET))
    return sorted(
        (p["name"], p["version"], p["license"], Path(p["manifest_path"]).parent)
        for p in metadata["packages"]
        if p["source"] and (p["name"], "v" + p["version"]) in required
    )


def read(path):
    return path.read_text(encoding="utf-8-sig").strip()


def collect():
    crates = packages()
    roots = {name: path for name, _, _, path in crates}
    apache = read(roots["winit"] / "LICENSE")
    fonts = roots["epaint_default_fonts"] / "fonts"
    quickjs = roots["rquickjs-sys"] / "quickjs"
    unicode_notice = re.search(
        r"/\*\s*(UNICODE LICENSE V3.*?)\*/", read(quickjs / "libunicode-table.h"), re.S
    ).group(1).strip()
    embedded = [
        ("Ubuntu Light", "Copyright 2011 Canonical Ltd.\n\n" + read(fonts / "UFL.txt")),
        ("Hack Regular", read(fonts / "Hack-Regular.txt")),
        ("egui-icons", read(fonts / "egui-icons.txt") + "\n\n" + read(fonts / "emoji-icon-font-mit-license.txt")),
        ("QuickJS", "Copyright (c) 2017-2025 Charlie Gordon\nCopyright (c) 2023 Marcin Kolny\n\n"
         + read(quickjs / "LICENSE") + "\n\n" + unicode_notice),
        ("Zstandard", read(roots["zstd-sys"] / "zstd/LICENSE")),
        ("Rust 标准库", "Copyright The Rust Project Developers\nhttps://github.com/rust-lang/rust\n\n" + apache),
    ]
    # 部分包把署名写进了各自的许可文件，需要保留原文。
    specific = {
        "chrono": "LICENSE.txt",
        "libm": "LICENSE.txt",
        "moxcms": "LICENSE.md",
        "pxfm": "LICENSE.md",
        "simd-adler32": "LICENSE.md",
        "tinyvec": "LICENSE-ZLIB.md",
        "zopfli": "COPYING",
    }
    extra = {
        "dpi": "LICENSE-LIBM-MIT",
        "epaint_default_fonts": "fonts/OFL.txt",
        "regex-syntax": "src/unicode_tables/LICENSE-UNICODE",
        "rustybuzz": "scripts/ms-use/COPYING",
        "tracing-core": "src/spin/LICENSE",
        "unicode-ident": "LICENSE-UNICODE",
        "zstd-sys": "LICENSE.BSD-3-Clause",
    }
    groups = defaultdict(list)
    for name, version, license_id, root in crates:
        if " AND " in license_id and name not in extra:
            raise ValueError(f"请核对组合许可：{name} {license_id}")
        mit = next((f for f in root.iterdir()
                    if re.fullmatch(r"license[-.]mit(\.md|\.txt)?", f.name, re.I)), None)
        if name in specific:
            text = read(root / specific[name])
        elif mit and "MIT" in license_id:
            text = read(mit)
        elif name in ("rquickjs-sys", "rquickjs-core"):
            text = read(roots["rquickjs"] / "LICENSE")
        elif name == "clipboard-win":
            text = read(roots["error-code"] / "LICENSE")  # Boost Software License 1.0
        elif name == "siphasher":
            text = read(root / "COPYING") + "\n\n" + apache
        elif "Apache-2.0" in license_id:
            text = read(root / "LICENSE") if (root / "LICENSE").is_file() else apache
        elif license_id in ("MIT", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "BSL-1.0", "Unicode-3.0"):
            text = read(root / "LICENSE")
        else:
            raise ValueError(f"请核对许可：{name} {version} {license_id}")
        for filename in ("COPYRIGHT", "NOTICE", "NOTICE.txt", "NOTICE.md"):
            if (root / filename).is_file():
                text += "\n\n" + read(root / filename)
        if name in extra:
            text += "\n\n" + read(root / extra[name])
        if name == "color_quant":
            text += "\n\n" + read(root / "src/lib.rs").split("*/", 1)[0].removeprefix("/*").strip()
        groups[text].append(f"{name} {version}")
    return {"embedded": embedded, "crates": [(names, text) for text, names in groups.items()]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="只核对已提交的声明")
    args = parser.parse_args()
    content = json.dumps(collect(), ensure_ascii=False, indent=2) + "\n"
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != content:
            raise SystemExit("组件声明与锁定依赖不一致，请复核并重新生成。")
    else:
        OUTPUT.write_text(content, encoding="utf-8", newline="\n")
