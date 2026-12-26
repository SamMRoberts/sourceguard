"""Build a locked native release and package only selected files."""
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
RUST = "1.100.1"


def build():
    compiler = subprocess.check_output(["rustc", "-vV"], text=True)
    info = dict(row.split(": ", 1) for row in compiler.splitlines() if ": " in row)
    if info["release"] != RUST:
        raise ValueError(f"Use rustc {RUST}")
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()
    flags = [f"--remap-path-prefix={ROOT}=/sourceguard",
             f"--remap-path-prefix={target}=/build",
             f"--remap-path-prefix={home}=/cargo"]
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), SOURCE_DATE_EPOCH="0")
    subprocess.run(["cargo", "build", "--locked", "--release"], env=env, check=True)
    return info["host"], target / "release/sourceguard"


def notices(host):
    command = ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
               "--filter-platform", host]
    packages = json.loads(subprocess.check_output(command))["packages"]
    for pkg in packages:
        if not pkg["source"]:
            continue
        root = Path(pkg["manifest_path"]).parent
        files = [p for p in root.iterdir() if p.name.upper().startswith(
            ("LICENSE", "COPYING", "NOTICE", "COPYRIGHT")) and p.is_file()]
        if not files and pkg["repository"] == "https://github.com/madsmtm/objc2":
            files = [ROOT / "tools/licenses/objc2.md"]
        if not files:
            raise ValueError(f"Missing license for {pkg['name']}")
        for path in files:
            yield f"licenses/{pkg['name']}-{pkg['version']}/{path.name}", path


def members(host, binary):
    files = {"bin/sourceguard": binary, "LICENSE": ROOT / "LICENSE",
             "INSTALL.md": ROOT / "docs/INSTALL.md",
             "examples/sourceguard.yml": ROOT / "sourceguard.yml",
             "examples/downstream/AGENTS.md": ROOT / "examples/downstream/AGENTS.md"}
    for name in ["requirements.txt", "versions.json", "package.json", "package-lock.json"]:
        files[f"tools/{name}"] = ROOT / "tools" / name
    for path in (ROOT / "docs").glob("*.md"):
        files[f"docs/{path.name}"] = path
    for name in ["README.md", "AGENTS.md", "docs/report-v1.schema.json", "Cargo.lock"]:
        files[name] = ROOT / name
    files.update(notices(host))
    return files


def package(out):
    os.chdir(ROOT)
    out.mkdir(parents=True, exist_ok=True)
    version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
    host, binary = build()
    prefix = f"sourceguard-{version}-{host}"
    archive = out / f"{prefix}.tar.gz"
    contents = members(host, binary)
    with archive.open("xb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w|") as tar:
            for name, path in sorted(contents.items()):
                data = path.read_bytes()
                entry = tarfile.TarInfo(f"{prefix}/{name}")
                entry.size = len(data)
                entry.mode = 0o755 if path == binary else 0o644
                tar.addfile(entry, io.BytesIO(data))
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    with (out / "SHA256SUMS").open("x") as manifest:
        manifest.write(f"{digest}  {archive.name}\n")
    print(archive, digest)


if __name__ == "__main__":
    package(Path(sys.argv[1]).resolve())
