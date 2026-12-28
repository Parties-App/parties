"""Tries unused_deps.py: `python3 test_unused_deps.py`. It needs the cargo of
rust-toolchain.toml and nothing from a registry: another version of cargo may
lay its files out in another way, and then nothing would be removed any more.
"""

import contextlib
import io
import json
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

import unused_deps

TOOLCHAIN = pathlib.Path(__file__).resolve().parents[2] / "rust-toolchain.toml"
COMMANDS = (
    "clippy --workspace --all-targets --locked --keep-going -- -D warnings",
    "test --workspace --locked --no-run",
)
# `app` is the workspace, with an executable; `shared` is what it depends on.
FILES = {
    "ws/Cargo.toml": '[workspace]\nmembers = ["app"]\nresolver = "2"\n',
    "ws/app/src/main.rs": 'fn main() {\n    println!("{}", shared::word());\n}\n',
    "ws/app/tests/runs.rs": '#[test]\nfn runs() {\n    assert!(!env!("CARGO_BIN_EXE_app").is_empty());\n}\n',
    "shared/Cargo.toml": '[package]\nname = "shared"\nversion = "0.1.0"\nedition = "2021"\n[features]\nmore = []\n',
    "shared/build.rs": 'fn main() {\n    println!("cargo:rustc-env=WORD=word");\n}\n',
    "shared/src/lib.rs": 'pub fn word() -> &\'static str {\n    env!("WORD")\n}\n',
}
APP = '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\nshared = { path = "../../shared", features = [%s] }\n'
A, B, C = "0123456789abcdef", "fedcba9876543210", "00112233445566ff"


def cargo(command):
    done = subprocess.run(["cargo", *command.split()], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", check=False)
    if done.returncode != 0:
        raise AssertionError(f"cargo {command} ended with {done.returncode}:\n{done.stdout}")


def names():
    return {f"{folder}/{entry.name}" for folder in unused_deps.FOLDERS for entry in (unused_deps.BUILT / folder).iterdir()}


def run(*commands):
    """What it writes on the page of the run, and its outputs for later steps."""
    said, output = io.StringIO(), pathlib.Path("output").absolute()
    output.write_text("", encoding="utf-8")
    with contextlib.redirect_stdout(said), mock.patch.dict(os.environ, {"GITHUB_OUTPUT": str(output)}):
        unused_deps.main(commands)
    return said.getvalue(), output.read_text(encoding="utf-8")


class InFolder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.here = pathlib.Path(folder.name)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(self.here)

    def write(self, files):
        for name, text in files.items():
            (self.here / name).parent.mkdir(parents=True, exist_ok=True)
            (self.here / name).write_text(text, encoding="ascii")


class WithCargo(InFolder):
    def build(self, features):
        self.write({"ws/app/Cargo.toml": APP % features})
        cargo("generate-lockfile --offline")
        for command in COMMANDS:
            cargo(command)

    def setUp(self):
        super().setUp()
        self.write(FILES)
        os.chdir("ws")
        shutil.copy(TOOLCHAIN, ".")
        self.build("")
        self.first = {name for name in names() if "shared-" in name}
        self.build('"more"')
        self.both = names()

    def test_only_what_the_last_build_used_stays(self):
        said, output = run(*COMMANDS)
        self.assertEqual(output, "removed=true\n")
        self.assertRegex(said, r"^::notice title=Compiled dependencies::removed \d+\.\d MB .* \d+ files and folders\n$")
        self.assertEqual(self.both - names(), self.first)
        artifacts = [message for command in COMMANDS for message in unused_deps.ask(command) if "fresh" in message]
        self.assertGreater(len(artifacts), 5)
        self.assertEqual([message["filenames"] for message in artifacts if not message["fresh"]], [])
        cargo("test --workspace --locked")
        self.assertEqual(self.both - names(), self.first)
        # What was kept after the first time is not kept again after the next.
        said, output = run(*COMMANDS)
        self.assertIn(" 0 files and folders", said)
        self.assertEqual(output, "")

    def test_a_build_that_fails_removes_nothing(self):
        self.write({"ws/app/tests/runs.rs": "not Rust"})
        said, output = run(*COMMANDS)
        self.assertEqual(output, "")
        self.assertRegex(said, "^::warning title=Compiled dependencies::nothing was removed .* CalledProcessError: [^\n]*\n$")
        self.assertEqual(self.both - names(), set())


class WithAnswers(InFolder):
    """The names of all systems, and answers that cargo does not give today."""

    STAYS = (
        f".fingerprint/serde-{A}/lib-serde", f"deps/serde-{A}.d", f"deps/libserde-{A}.rlib", f"deps/libserde-{A}.rmeta",
        f".fingerprint/serde-{B}/run-build-script-build-script-build", f"build/serde-{B}/out/made.rs",
        # An executable of the workspace, of which cargo names only the copy.
        f".fingerprint/parties-desktop-{C}/bin-parties", f"deps/parties-{C}.exe", f"deps/parties-{C}.pdb",
        f"deps/parties-{C}.dSYM/Contents/Info.plist", f"deps/parties-{C}.parties.{'a' * 16}-cgu.0.rcgu.o", "deps/parties.pdb",
    )
    OLD = "aaaaaaaaaaaaaaaa"
    GOES = (
        f".fingerprint/serde-{OLD}/lib-serde", f"build/serde-{OLD}/out/made.rs", f"deps/serde_derive-{OLD}.dll",
        f"deps/serde_derive-{OLD}.dll.lib", f"deps/libserde_derive-{OLD}.dylib", f"deps/libserde_derive-{OLD}.so",
        f"deps/libserde-{OLD}.rlib", f"deps/settings-{OLD}", f"deps/settings-{OLD}.exe", f"deps/settings-{OLD}.pdb",
        f"deps/settings-{OLD}.dSYM/Contents/Info.plist", f"deps/settings-{OLD}.settings.{A}-cgu.0.rcgu.o",
    )

    def setUp(self):
        super().setUp()
        self.fill()

    def fill(self):
        self.write({f"target/debug/{name}": "" for name in self.STAYS + self.GOES})

    def files(self):
        return {path.relative_to("target/debug").as_posix() for path in pathlib.Path("target/debug").rglob("*") if path.is_file()}

    def answer(self, root="/home/runner/work/target/debug", ends=(True,), **other):
        """The lines of an answer; `other` replaces what the first message says."""
        slash = "\\" if "\\" in root else "/"
        registry = "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.1"
        artifact = {"reason": "compiler-artifact", "package_id": registry, "filenames": [slash.join((root, "deps", f"libserde-{A}.rlib"))]}
        program = {
            "reason": "compiler-artifact", "package_id": "path+file:///home/apps/desktop#parties-desktop@0.0.0",
            "filenames": [slash.join((root, "parties"))],
        }
        script = {"reason": "build-script-executed", "package_id": registry, "out_dir": slash.join((root, "build", f"serde-{B}", "out"))}
        messages = [artifact | other, program, script, *({"reason": "build-finished", "success": end} for end in ends)]
        return "\n".join(["Not of cargo", *(json.dumps(message) for message in messages), ""])

    def run_with(self, answer):
        with mock.patch.object(subprocess, "run", return_value=mock.Mock(stdout=answer)) as asked:
            said, output = run(COMMANDS[0])
        command = "clippy --workspace --all-targets --locked --keep-going --message-format=json -- -D warnings"
        self.assertEqual(asked.call_args.args[0], ["cargo", *command.split()])
        return said, output

    def test_the_names_of_every_system(self):
        for root in ("/home/runner/work/target/debug", "D:\\a\\target\\debug"):
            self.fill()
            said, output = self.run_with(self.answer(root))
            self.assertIn("::notice ", said)
            self.assertEqual(output, "removed=true\n")
            self.assertEqual(self.files(), set(self.STAYS))

    def test_an_answer_that_is_not_understood_removes_nothing(self):
        for answer in (
            "",
            "{",
            '{"reason": "build-finished", "success": true}',
            self.answer(ends=()),
            self.answer(ends=(False,)),
            self.answer(filenames=None),
            # A hash or a package that has no state here: another layout.
            self.answer(filenames=[f"/target/debug/deps/libserde-{'b' * 16}.rlib"]),
            self.answer(filenames=[f"/target/debug/build/serde/{A}/out/libserde.rlib"], package_id="path+file:///home/gone#0.1.0"),
        ):
            said, output = self.run_with(answer)
            self.assertEqual(output, "", answer)
            self.assertRegex(said, "^::warning title=Compiled dependencies::nothing was removed [^\n]*\n$", answer)
            self.assertEqual(self.files(), {*self.STAYS, *self.GOES}, answer)

    def test_a_removal_that_ends_halfway_is_not_to_be_kept(self):
        with mock.patch.object(pathlib.Path, "unlink", side_effect=PermissionError("in use")):
            said, output = self.run_with(self.answer())
        self.assertRegex(said, "^::warning title=Compiled dependencies::not all was removed .* in use\n$")
        self.assertEqual(output, "")
        self.assertLess(self.files(), {*self.STAYS, *self.GOES})

    def test_a_package_by_its_id(self):
        for package_id, name in (
            ("registry+https://github.com/rust-lang/crates.io-index#serde@1.0.1", "serde"),
            ("path+file:///home/crates/parties-proto#0.0.0", "parties-proto"),
            ("git+https://github.com/ivanzaida/lurq?tag=v0.90.0#0.90.0", "lurq"),
        ):
            self.assertEqual(unused_deps.package_name(package_id), name)


if __name__ == "__main__":
    unittest.main()
