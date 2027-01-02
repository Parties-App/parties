"""Tries run_tests.py: `python3 test_run_tests.py`. It needs cargo and nothing
from a registry.
"""

import contextlib
import io
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import run_tests

TOOLCHAIN = pathlib.Path(__file__).resolve().parents[2] / "rust-toolchain.toml"
# Two crates: programs of each kind, and one that fails among others only.
FILES = {
    "Cargo.toml": '[workspace]\nmembers = ["one", "two"]\nresolver = "2"\n',
    "one/Cargo.toml": '[package]\nname = "one"\nversion = "0.1.0"\nedition = "2021"\n',
    "one/src/lib.rs": "/// ```\n/// assert!(one::yes());\n/// ```\npub fn yes() -> bool {\n    true\n}\n\n#[test]\nfn inside() {}\n",
    "one/src/bin/tool.rs": "fn main() {}\n\n#[test]\nfn of_the_tool() {}\n",
    "one/examples/shown.rs": "fn main() {\n    panic!();\n}\n",
    "one/tests/place.rs": """
        #[test]
        fn runs_in_its_folder() {
            assert!(std::path::Path::new("src/lib.rs").exists());
            assert!(std::env::var("CARGO_MANIFEST_DIR").unwrap().ends_with("one"));
        }

        // Cargo knew it when it compiled this.
        #[test]
        fn starts_the_same_rust_in_any_folder() {
            assert_eq!(std::env::var("RUSTUP_TOOLCHAIN").unwrap(), env!("RUSTUP_TOOLCHAIN"));
        }

        #[test]
        #[ignore]
        fn left_out() {}
    """,
    "two/Cargo.toml": '[package]\nname = "two"\nversion = "0.1.0"\nedition = "2021"\n[[test]]\nname = "bare"\nharness = false\n',
    "two/src/lib.rs": "",
    "two/tests/bare.rs": "fn main() {}\n",
}
# Fails when it runs for the first time.
SHAKY = """
    #[test]
    fn second_time_lucky() {
        assert!(std::fs::create_dir("../seen").is_err());
    }
"""
BROKEN = "#[test]\nfn never() {\n    panic!(\"what it says\");\n}\n"


class Runs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        before = os.getcwd()
        self.addCleanup(os.chdir, before)
        os.chdir(folder.name)
        for name, text in FILES.items():
            self.write(name, text)
        self.write("rust-toolchain.toml", TOOLCHAIN.read_text(encoding="utf-8"))
        self.environment = mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(pathlib.Path("target").absolute())})
        self.environment.start()
        self.addCleanup(self.environment.stop)

    def write(self, name, text):
        path = pathlib.Path(name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def run_it(self, *more):
        """How it ends, what it says and what it leaves for annotate.py."""
        said, failures = io.StringIO(), pathlib.Path("failures.log")
        said.reconfigure = lambda **_: None
        command = ["run_tests.py", "--at-once", "3", "--failures", str(failures), "--workspace", *more]
        with contextlib.redirect_stdout(said), mock.patch.object(sys, "argv", command):
            code = run_tests.main()
        return code, said.getvalue(), failures.read_text(encoding="utf-8") if failures.exists() else ""

    def test_runs_what_cargo_test_runs(self):
        code, said, failures = self.run_it()
        self.assertEqual((code, failures), (0, ""), said)
        # The libraries, the tool, `place` and `bare`, and the documentation.
        self.assertIn("6 programs, 0 failed, 0 passed only alone; 5 tests passed, 0 failed, 1 ignored", said)
        whole = subprocess.run(["cargo", "test", "--workspace"], capture_output=True, encoding="utf-8", check=True)
        ran = lambda text: sorted(line for line in text.split("\n") if line.startswith("test ") and " ... " in line)
        self.assertEqual(ran(said), ran(whole.stdout))

    def test_what_passes_only_alone_is_named(self):
        self.write("one/tests/shaky.rs", SHAKY)
        code, said, failures = self.run_it()
        self.assertEqual((code, failures), (0, ""), said)
        self.assertIn("::warning title=Passed only alone::one tests/shaky.rs: second_time_lucky\n", said)
        self.assertIn("7 programs, 0 failed, 1 passed only alone", said)

    def test_what_fails_twice_fails_the_run(self):
        self.write("one/tests/broken.rs", BROKEN)
        code, said, failures = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("7 programs, 1 failed, 0 passed only alone; 5 tests passed, 1 failed, 1 ignored", said)
        self.assertIn("error: failed: one tests/broken.rs\n", said)
        self.assertNotIn("Passed only alone", said)
        self.assertIn("what it says", failures)
        self.assertNotIn("runs_in_its_folder", failures)

    def test_a_test_in_the_documentation_that_fails_fails_the_run(self):
        self.write("two/src/lib.rs", "//! ```\n//! panic!();\n//! ```\n")
        code, said, _ = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("error: failed: tests in the documentation\n", said)

    def test_what_does_not_compile_fails_the_run(self):
        self.write("two/src/lib.rs", "nonsense")
        with self.assertRaises(SystemExit) as ended:
            self.run_it()
        self.assertNotIn(ended.exception.code, (0, None))

    def test_what_hangs_is_ended_with_what_it_said(self):
        waits = "import time; print('began', end='', flush=True); time.sleep(60)"
        outcome = run_tests.run(run_tests.Program("waits", (sys.executable, "-c", waits), os.getcwd()), longest=3)
        self.assertFalse(outcome.passed)
        self.assertIn("began\nerror: waits was not done after 3 s", outcome.said)
        self.assertLess(outcome.seconds, 30)
        with mock.patch.object(run_tests, "run", side_effect=AssertionError("it runs again")):
            self.assertEqual(run_tests.run_again([outcome]), ([outcome], 0))

    def test_the_long_ones_begin(self):
        named = [run_tests.Program(f"ui tests/{name}.rs", (), "") for name in ("a", "cache", "b", "keyboard")]
        self.assertEqual([program.name[9:-3] for program in run_tests.in_order(named)], ["keyboard", "cache", "a", "b"])


if __name__ == "__main__":
    unittest.main()
