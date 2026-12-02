"""Summarize Cargo's workspace test log by crate without changing the test command."""

import os
import re
import sys
from pathlib import Path

result = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;")
gui_binary = re.compile(r"[/\\]putiacnc-[0-9a-f]+\)$")
counts = {"Core": [0, 0, 0, 0], "GUI": [0, 0, 0, 0]}
suite = None

log = Path(sys.argv[1])
if log.is_file():
    with log.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            heading = line.strip()
            if heading.startswith(("Running unittests ", "Running tests/")):
                suite = "GUI" if gui_binary.search(heading) else "Core"
            elif heading.startswith("Doc-tests "):
                suite = "GUI" if heading == "Doc-tests putiacnc_gui" else "Core"
            match = result.match(line)
            if match and suite is not None:
                for index, value in enumerate((1, *map(int, match.groups()))):
                    counts[suite][index] += value
                suite = None

print("## Workspace checks\n")
print(f"- Workspace tests — **{os.environ['TESTS_OUTCOME']}**")
print(f"- Clippy — **{os.environ['CLIPPY_OUTCOME']}**\n")
print("| Suite | Completed harnesses | Passed | Failed | Ignored |")
print("| --- | ---: | ---: | ---: | ---: |")
for name, totals in counts.items():
    print(f"| {name} | " + " | ".join(map(str, totals)) + " |")
print("\nCounts cover completed harnesses. See the job log and workspace-diagnostics for Cargo errors and test output.")
