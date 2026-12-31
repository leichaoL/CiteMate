"""核对 Git 暂存快照，生成 Windows x64 单文件发行版和发布说明。"""
import argparse
import hashlib
import io
from pathlib import Path, PurePosixPath
import re
import subprocess
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
PUBLIC_DOCS = {"csl-publishing.md"}
PUBLIC_SCRIPTS = {
    "build-release.ps1", "publish-release.ps1", "release.py", "collect-licenses.py",
    "bundle-csl.py", "sync-csl.ps1", "verify-csl.ps1", "verify-journals.py",
    "measure-check.py", "render-journals.py",
}
RESOURCES = {"assets/csl/" + f + ".zip" for f in ("catalog", "processor", "styles")}
SENSITIVE = re.compile(
    rb"(?i)(?:[a-z]:[\\/]+(?:users|documents and settings)[\\/]|(?<![\w/])/(?:home|users)/[^/\s]+/"
    rb"|-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|github_pat_[a-z0-9_]{30,}"
    rb"|gh[pousr]_[a-z0-9]{36,}|AKIA[A-Z0-9]{16}|(?<![\w-])sk-[a-z0-9_-]{32,})"
)


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def check_path(name):
    p = PurePosixPath(name)
    root = p.parts[0].casefold()
    if (p.is_absolute() or ".." in p.parts or "\\" in name
            or root in {"verification", "samples-private", "citmatedata", "citematedata", "target",
                        "trash", ".workbuddy", ".codex-attachments", ".git", ".vs", ".idea"}
            or p.name.casefold().startswith(".env")
            or name.casefold() in {"agents.md", "todo.md", "architecture.md", "tests/engine.rs"}
            or p.suffix.lower() in {".csv", ".doc", ".docm", ".docx", ".exe", ".pdb", ".db", ".sqlite",
                                    ".pfx", ".pem", ".key", ".7z", ".rar", ".log"}
            or (p.suffix.lower() == ".zip" and name not in RESOURCES)
            or (root == "docs" and name[5:] not in PUBLIC_DOCS)
            or (root == "scripts" and name[8:] not in PUBLIC_SCRIPTS)):
        raise SystemExit("暂存区含非公开路径或未审核的文档、脚本、归档。请在本机核对 git diff --cached。")


def check_bytes(data):
    if SENSITIVE.search(data) or SENSITIVE.search(data.replace(b"\0", b"")):
        raise SystemExit("检测到疑似本机路径或凭据，已停止。")


def inspect_source(tag):
    tree = git("write-tree").strip().decode()
    with zipfile.ZipFile(io.BytesIO(git("archive", "--format=zip", tree))) as src:
        for entry in src.infolist():
            if entry.is_dir():
                continue
            check_path(entry.filename)
            data = src.read(entry)
            check_bytes(data)
            if entry.filename in RESOURCES:
                with zipfile.ZipFile(io.BytesIO(data)) as archive:
                    for part in archive.infolist():
                        if not part.is_dir():
                            check_path(part.filename)
                            check_bytes(archive.read(part))
        version = tomllib.loads(src.read("Cargo.toml").decode())["package"]["version"]
        if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or (tag and tag != "v" + version):
            raise SystemExit("标签须与 Cargo.toml 的 v主版本.次版本.修订号一致。")
        if f"**版本 {version}**" not in src.read("README.md").decode():
            raise SystemExit("README.md 版本不一致。")
        sections = re.split(r"^## +([^\n]+)\n", src.read("CHANGELOG.md").decode(), flags=re.M)
        if (sections[1:2] != [version] or sections[1::2].count(version) != 1
                or not sections[2].strip()):
            raise SystemExit("版本日志首项须对应当前版本，且内容非空、版本唯一。")
        return version, sections[2].strip(), src.read("LICENSE")


def package(version, notes, license_text):
    exe = (ROOT / "target/release/citemate.exe").read_bytes()
    check_bytes(exe)
    pe = int.from_bytes(exe[60:64], "little")
    if (exe[:2] != b"MZ" or exe[pe:pe+6] != b"PE\0\0\x64\x86"
            or exe[pe+24:pe+26] != b"\x0b\x02"):
        raise SystemExit("发布文件必须是 Windows x64 的 PE32+ 程序。")
    if license_text not in exe or b"Common Public Attribution License" not in exe:
        raise SystemExit("程序缺少内嵌许可。")
    if re.search(r"^SHA-256 ", notes, re.M):
        raise SystemExit("SHA-256 由发布脚本写入，请从版本日志中移除。")
    dest = ROOT / "target/distribution"
    dest.mkdir()
    path = dest / "CiteMate-x64.exe"
    path.write_bytes(exe)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    (dest / "notes.md").write_text(f"{notes}\n\nSHA-256 `{digest}`\n", encoding="utf-8", newline="\n")
    print(path.name, version, digest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="核对待发布的标签")
    parser.add_argument("--pack", action="store_true", help="暂存已验证的 x64 程序并生成发布说明")
    args = parser.parse_args()
    metadata = inspect_source(args.tag)
    print("已核对源码和版本", metadata[0])
    if args.pack:
        package(*metadata)
