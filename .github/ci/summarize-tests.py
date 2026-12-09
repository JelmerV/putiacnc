"""Summarize the workspace tests for the run summary.

Arguments: nextest JUnit files (target/nextest/ci/junit.xml) and Cargo logs of the doc tests, in any order.
The JUnit files give the counts per crate and the slowest tests; a doc-test log gives the doc-test counts.
"""

import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

SLOWEST = 15
doc_result = re.compile(
    r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored; .*finished in ([\d.]+)s"
)
# Suite: [passed, failed, skipped, seconds]
counts = {"Core": [0, 0, 0, 0.0], "GUI": [0, 0, 0, 0.0], "Doc tests": [0, 0, 0, 0.0]}
times = []

for filename in sys.argv[1:]:
    path = Path(filename)
    if not path.is_file():
        continue
    if path.suffix == ".xml":
        for suite in ET.parse(path).getroot().iter("testsuite"):
            name = suite.get("name", "")
            totals = counts["GUI" if name.startswith("putiacnc-gui") else "Core"]
            for case in suite.iter("testcase"):
                seconds = float(case.get("time") or 0)
                if case.find("skipped") is not None:
                    totals[2] += 1
                    continue
                failed = case.find("failure") is not None or case.find("error") is not None
                totals[1 if failed else 0] += 1
                totals[3] += seconds
                times.append((seconds, name, case.get("name", ""), failed))
    else:
        with path.open(encoding="utf-8", errors="replace") as lines:
            for line in lines:
                if match := doc_result.match(line):
                    passed, failed, ignored, duration = match.groups()
                    totals = counts["Doc tests"]
                    totals[0] += int(passed)
                    totals[1] += int(failed)
                    totals[2] += int(ignored)
                    totals[3] += float(duration)

print("## Workspace checks\n")
for label, variable in (
    ("Workspace tests", "TESTS_OUTCOME"),
    ("Doc tests", "DOCTESTS_OUTCOME"),
    ("Clippy", "CLIPPY_OUTCOME"),
):
    if outcome := os.environ.get(variable):
        print(f"- {label} — **{outcome}**")
print()
print("| Suite | Passed | Failed | Skipped | Test time |")
print("| --- | ---: | ---: | ---: | ---: |")
for name, (passed, failed, skipped, seconds) in counts.items():
    print(f"| {name} | {passed} | {failed} | {skipped} | {seconds:.1f}s |")
failed = [t for t in times if t[3]]
if failed:
    print("\n### Failed\n")
    for _, binary, test, _ in failed[:30]:
        print(f"- `{binary}` `{test}`")
if times:
    print(f"\n### Slowest {SLOWEST} tests\n")
    print("| Seconds | Binary | Test |")
    print("| ---: | --- | --- |")
    for seconds, binary, test, _ in sorted(times, reverse=True)[:SLOWEST]:
        print(f"| {seconds:.1f} | `{binary}` | `{test}` |")
print("\nTest time adds up each test's own time; nextest runs them in parallel. Output of failed tests is in the job log and workspace-diagnostics.")
