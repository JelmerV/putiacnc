"""Summarize Cargo's test logs by crate."""

import os
import re
import sys
from pathlib import Path

result = re.compile(
    r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; .*finished in ([\d.]+)s"
)
gui_binary = re.compile(r"[/\\]putiacnc-[0-9a-f]+\)$")
counts = {"Core": [0, 0, 0, 0], "GUI": [0, 0, 0, 0]}
seconds = {"Core": 0.0, "GUI": 0.0}
for filename in sys.argv[1:]:
    log = Path(filename)
    if not log.is_file():
        continue
    suite = None
    with log.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            heading = line.strip()
            if heading.startswith(("Running unittests ", "Running tests/")):
                suite = "GUI" if gui_binary.search(heading) else "Core"
            elif heading.startswith("Doc-tests "):
                suite = "GUI" if heading == "Doc-tests putiacnc_gui" else "Core"
            match = result.match(line)
            if match and suite is not None:
                passed, failed, ignored, duration = match.groups()
                for index, value in enumerate((1, int(passed), int(failed), int(ignored))):
                    counts[suite][index] += value
                seconds[suite] += float(duration)
                suite = None

print("## Workspace checks\n")
for label, variable in (
    ("Workspace tests", "TESTS_OUTCOME"),
    ("Doc tests", "DOCTESTS_OUTCOME"),
    ("Clippy", "CLIPPY_OUTCOME"),
):
    if outcome := os.environ.get(variable):
        print(f"- {label} — **{outcome}**")
print()
print("| Suite | Completed harnesses | Passed | Failed | Ignored | Harness time |")
print("| --- | ---: | ---: | ---: | ---: | ---: |")
for name, totals in counts.items():
    print(f"| {name} | " + " | ".join(map(str, totals)) + f" | {seconds[name]:.2f}s |")
print("\nCounts cover completed harnesses. See the job log and workspace-diagnostics for Cargo errors and test output.")
