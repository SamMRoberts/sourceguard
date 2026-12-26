"""Build twice in independent directories and smoke test the extracted CLI."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile


def build(out):
    env = dict(os.environ, CARGO_TARGET_DIR=str(out / "build"))
    subprocess.run([sys.executable, "tools/package_release.py", out], env=env, check=True)
    archive, = out.glob("sourceguard-*.tar.gz")
    expected = hashlib.sha256(archive.read_bytes()).hexdigest()
    assert (out / "SHA256SUMS").read_text() == f"{expected}  {archive.name}\n"
    return archive


def verify(destination):
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        first = build(folder / "first")
        second = build(destination)
        assert first.read_bytes() == second.read_bytes(), "release bytes differ"
        with tarfile.open(second) as archive:
            archive.extractall(folder, filter="data")
        root = folder / second.name.removesuffix(".tar.gz")
        for name in ["LICENSE", "INSTALL.md", "tools/package-lock.json",
                     "tools/requirements.txt", "tools/versions.json", "docs/analyzers.md",
                     "examples/downstream/AGENTS.md", "docs/coding-agents.md"]:
            assert (root / name).is_file(), name
        binary = root / "bin/sourceguard"
        subprocess.run([binary, "doctor"], check=True)
        subprocess.run([binary, "check", "--format=sarif"], check=True, stdout=subprocess.DEVNULL)
        print("Byte-identical archives and extracted CLI verified")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve())
