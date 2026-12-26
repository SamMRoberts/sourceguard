"""Embedded bridge to the pinned scoring API. Never import scanned modules."""
import json
from pathlib import Path
import sys

from complexipy import code_complexity


for name in sys.argv[1:]:
    text = Path(name).read_bytes().decode("utf-8")
    result = code_complexity(text, no_ignore=True, with_plans=False)
    functions = [
        (f.name, f.line_start, f.line_end, f.complexity) for f in result.functions
    ]
    print(json.dumps((name, functions)))
