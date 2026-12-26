"""Run from a trusted checkout with pinned tools on PATH. Output JSON lines."""
import json
import os
from pathlib import Path
import platform
import resource
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target/release/sourceguard"
REPEATS = 5
COPIES = 64


def fixture(folder):
    def git(*args):
        subprocess.run(["git", "-c", "core.hooksPath=/dev/null", *args],
                       cwd=folder, check=True, timeout=30,
                       env={"PATH": os.environ["PATH"], "GIT_CONFIG_NOSYSTEM": "1",
                            "GIT_CONFIG_GLOBAL": "/dev/null"})

    git("init", "--quiet")
    (folder / "sourceguard.yml").write_text("version: 1\n")
    names = []
    for index in range(COPIES):
        for ext in ("rs", "py", "ts"):
            name = f"file{index:03}.{ext}"
            template = (ROOT / f"tests/fixtures/metrics/sample.{ext}").read_text()
            code = "".join(template.replace("choose", f"choose{n}") for n in range(8))
            (folder / name).write_text(code)
            names.append(name)
    git("add", ".")
    git("-c", "user.name=Benchmark", "-c", "user.email=bench@example.invalid",
        "commit", "--quiet", "-m", "Fixture")
    for name in names[:3]:
        with (folder / name).open("a") as stream:
            stream.write("\n")
    return names


def measure(folder, label, command, repeats=REPEATS, expected=None):
    times = []
    first = None
    for _ in range(repeats):
        start = time.perf_counter()
        result = subprocess.run(command, cwd=folder, capture_output=True, check=True, timeout=60)
        output = result.stdout
        times.append((time.perf_counter() - start) * 1000)
        if expected and result.stderr.strip() != expected:
            raise ValueError(result.stderr)
        if first is not None and first != output:
            raise ValueError(f"Unstable stdout for {label}")
        first = output
    print(json.dumps({"case": label, "median_ms": round(statistics.median(times), 2),
                      "times_ms": [round(t, 2) for t in times]}), flush=True)
    return first


def scope(folder, name, files, extra):
    data = measure(folder, name, [CLI, "scan", "--format", "json", *extra])
    with tempfile.TemporaryDirectory() as cache:
        cmd = [CLI, "scan", "--format", "json", *extra, "--cache-dir", cache]
        cold = measure(folder, name + "-cold", cmd, 1, b"cache miss")
        warm = measure(folder, name + "-warm", cmd, REPEATS, b"cache hit")
        if cold != data or warm != data:
            raise ValueError("Cache changed the report")
    report = json.loads(data)
    if report["status"] != "passed" or report["scope"]["files_selected"] != len(files):
        raise ValueError(report["scope"])
    print(json.dumps({"scope": name, "files": len(files),
                      "bytes": sum((folder / f).stat().st_size for f in files)}))
    measure(folder, name + "-lizard", [sys.executable, "-I", "-B", "-m", "lizard",
                                       "--csv", "--no-gitignore", *files])
    measure(folder, name + "-ast", [shutil.which("ast-grep"), "scan", "-c",
                                    ROOT / "sgconfig.yml", "--inspect", "entity",
                                    "--json=compact", "-j", "1", *files])
    py = [f for f in files if f.endswith(".py")]
    bridge = (ROOT / "src/analyzers/complexipy.py").read_text()
    measure(folder, name + "-cognitive", [sys.executable, "-I", "-B", "-c", bridge, *py])


def main():
    print(json.dumps({"platform": platform.platform(), "python": platform.python_version(),
                      "pins": json.loads((ROOT / "tools/versions.json").read_text())}))
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        names = fixture(folder)
        subprocess.run([CLI, "doctor"], cwd=folder, check=True, capture_output=True, timeout=30)
        measure(folder, "spawn", ["/usr/bin/true"])
        measure(folder, "doctor", [CLI, "doctor"])
        scope(folder, "full", names, [])
        scope(folder, "changed", names[:3], ["--changed"])
        peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
        print(json.dumps({"max_child_rss_kib": peak // 1024 if sys.platform == "darwin" else peak}))


if __name__ == "__main__":
    main()
