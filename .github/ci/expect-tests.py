"""Fail when a `cargo test` log shows that no test ran.

    cargo test ... 2>&1 | tee run.log
    python3 .github/ci/expect-tests.py run.log [--min N]

`cargo test` with a name filter that matches nothing (a renamed test, a module moved into the integration binary) prints
"0 passed" for every binary and exits 0. This reads the "test result:" lines, adds up the passed tests, and exits 1 when
there are fewer than N (default 1) or when the log has no result line at all. Failures are left to Cargo's own exit
status. Tested by test_ci_scripts.py.
"""

import argparse
import re
import sys

RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored;")


def passed_tests(lines):
    """(passed, number of result lines) in a Cargo test log."""
    passed = results = 0
    for line in lines:
        if match := RESULT.match(line):
            results += 1
            passed += int(match.group(1))
    return passed, results


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("log")
    parser.add_argument("--min", type=int, default=1)
    args = parser.parse_args(argv)
    try:
        with open(args.log, encoding="utf-8", errors="replace") as lines:
            passed, results = passed_tests(lines)
    except OSError as error:
        print(f"::error::cannot read the test log {args.log}: {error}")
        return 1
    if results == 0:
        print(f"::error::{args.log} has no 'test result:' line: the tests did not build or did not run")
        return 1
    if passed < args.min:
        print(f"::error::{args.log}: {passed} tests passed, expected at least {args.min}; the filter selects too few tests")
        return 1
    print(f"{args.log}: {passed} tests passed ({results} test binaries)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
