"""Exercise the module audit through its command-line entry point."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "modgraph.py"


class ModgraphTests(unittest.TestCase):
    def test_nested_imports_keep_siblings_and_exclude_submodules(self):
        tree = "{\n    toolpath::{input::{self, Config}, plan},\n    shapes as geometry,\n};\n"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src").mkdir()
            (root / "gui/src").mkdir(parents=True)
            (root / "src/entry.rs").write_text(f"\nuse crate::{tree}", encoding="utf-8")
            (root / "src/toolpath.rs").touch()
            (root / "src/shapes.rs").write_text("use crate::entry;\n", encoding="utf-8")
            (root / "src/plan.rs").touch()
            (root / "gui/src/main.rs").write_text(
                f"use putiacnc_core::{tree}\nuse putiacnc_core::toolpath::input;\n",
                encoding="utf-8",
            )
            edges_path = root / "edges.json"
            result = subprocess.run(
                [sys.executable, "-I", str(SCRIPT), tmp, str(edges_path)],
                check=True,
                capture_output=True,
                text=True,
            )
            edges = json.loads(edges_path.read_text(encoding="utf-8"))

        self.assertEqual(edges["entry"], {
            "toolpath": ["src/entry.rs", 2, 1],
            "shapes": ["src/entry.rs", 2, 1],
        })
        self.assertIn("SCC size 2: entry shapes", result.stdout)
        gui = result.stdout.split("## GUI -> core", 1)[1].splitlines()[1:]
        self.assertEqual(gui, ["  toolpath\t2\t1", "  shapes\t1\t1"])
