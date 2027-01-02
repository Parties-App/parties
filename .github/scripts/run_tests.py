"""Runs the test programs of the workspace several at a time:
`python3 run_tests.py [--at-once N] [--failures <log>] <what cargo test is given>`,
in the folder of the workspace.

`cargo test` runs one program after the other, and most of ours wait for a clock
or for a server more than they compute. Cargo is asked which programs there are,
as https://doc.rust-lang.org/cargo/reference/external-tools.html#json-messages
says, so nothing here lists them. The tests in the documentation are run by
cargo itself, as one more program.

A program that fails runs once more when all others are done, alone. If it
passes then, the run is green and says so by name, in a warning on its page: a
test that a busy machine breaks is still to be corrected. One that hangs is
ended and not tried again, for that would take as long once more.

What the programs say goes to the output, each in one piece when it ends. With
`--failures` what failed for good is added to that file as well, for annotate.py.
"""

import argparse
import concurrent.futures
import dataclasses
import functools
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import tempfile
import time

# The ones that take minutes, by name: a long one that begins last keeps the
# run waiting. Only the time depends on this list, not what is run.
FIRST = ("keyboard", "cache", "glyph_atlas", "stream_sound", "last_press", "share_behind", "translated", "contrast")
# Above the longest one: `keyboard` took 25 minutes on a Mac of Intel with four
# at a time. It ends what hangs, so that the others are heard.
LONGEST = 40 * 60
RESULT = re.compile(r"^test result: .*?(\d+) passed; (\d+) failed; (\d+) ignored", re.MULTILINE)
FAILED = re.compile(r"^test (.+?) \.\.\. .*FAILED", re.MULTILINE)
COLOUR = re.compile(r"\x1b\[[0-9;]*m")


@dataclasses.dataclass(frozen=True)
class Program:
    name: str
    command: tuple
    folder: str


@dataclasses.dataclass(frozen=True)
class Outcome:
    program: Program
    passed: bool
    said: str
    seconds: float
    hung: bool = False

    def counts(self):
        """Tests that passed, failed and were ignored."""
        found = [tuple(map(int, numbers)) for numbers in RESULT.findall(self.said)]
        return tuple(map(sum, zip(*found))) if found else (0, 0, 0)


def programs_in(answer):
    """The test programs that cargo names in its answer, each once."""
    found = {}
    for line in answer.split("\n"):
        message = json.loads(line) if line.startswith("{") else {}
        if message.get("reason") != "compiler-artifact" or not message["profile"]["test"] or not message["executable"]:
            continue
        folder = os.path.dirname(message["manifest_path"])
        source = os.path.relpath(message["target"]["src_path"], folder).replace("\\", "/")
        name = f"{os.path.basename(folder)} {source}"
        found[message["executable"]] = Program(name, (message["executable"],), folder)
    return list(found.values())


def ask_cargo(arguments):
    command = ["cargo", "test", *arguments, "--no-run", "--message-format=json-render-diagnostics"]
    answer = subprocess.run(command, stdout=subprocess.PIPE, encoding="utf-8", check=False)
    if answer.returncode:
        sys.exit(answer.returncode)
    programs = programs_in(answer.stdout)
    if not programs:
        sys.exit("error: cargo named no test program")
    return programs


def in_order(programs):
    """The long ones first, the others as cargo names them."""
    last = len(FIRST)

    def place(program):
        stem = pathlib.PurePosixPath(program.name).stem
        return FIRST.index(stem) if stem in FIRST else last

    return sorted(programs, key=place)


def environment(program):
    """What cargo gives a test program: its folder, and where the libraries of Rust are.

    And the toolchain, which rustup gives with cargo: a test that starts cargo in
    a folder outside the repository gets the one of the repository too.
    """
    given = dict(os.environ, CARGO_MANIFEST_DIR=program.folder, RUSTUP_TOOLCHAIN=toolchain())
    places = [os.path.dirname(program.command[0]), *rust_libraries()]
    name = {"win32": "PATH", "darwin": "DYLD_FALLBACK_LIBRARY_PATH"}.get(sys.platform, "LD_LIBRARY_PATH")
    before = given.get(name)
    if not before and sys.platform == "darwin":
        # Where dyld looks when nothing is set, by its manual.
        before = "/usr/local/lib:/usr/lib"
    given[name] = os.pathsep.join([*places, *filter(None, [before])])
    return given


@functools.cache
def toolchain():
    """Its name, which the answer of rustup begins with."""
    asked = ["rustup", "show", "active-toolchain"]
    return subprocess.run(asked, stdout=subprocess.PIPE, encoding="utf-8", check=True).stdout.split()[0]


@functools.cache
def rust_libraries():
    def ask(what):
        return subprocess.run(["rustc", "--print", what], stdout=subprocess.PIPE, encoding="utf-8", check=True).stdout.strip()

    return [os.path.join(ask("sysroot"), "bin"), ask("target-libdir")]


def end(process):
    """Ends a program and what it started."""
    if sys.platform == "win32":
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True, check=False)
    else:
        os.killpg(process.pid, signal.SIGKILL)
    process.wait()


def run(program, longest=LONGEST):
    began = time.monotonic()
    is_cargo = program.command[0] == "cargo"
    # A file and not a pipe: what a program leaves running would hold a pipe open.
    with tempfile.TemporaryFile() as said:
        process = subprocess.Popen(
            program.command,
            cwd=program.folder,
            env=None if is_cargo else environment(program),
            stdin=subprocess.DEVNULL,
            stdout=said,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        hung = False
        try:
            code = process.wait(longest)
            note = f"error: {program.name} ended with {code}\n" if code else ""
        except subprocess.TimeoutExpired:
            end(process)
            code, hung, note = 1, True, f"error: {program.name} was not done after {longest} s and was ended\n"
        said.seek(0)
        text = COLOUR.sub("", said.read().decode("utf-8", "replace")).replace("\r\n", "\n")
    if note and not text.endswith("\n"):
        text += "\n"
    return Outcome(program, code == 0, text + note, time.monotonic() - began, hung)


def show(outcome):
    print(f"     Running {outcome.program.name}: {outcome.seconds:.1f} s\n{outcome.said}", flush=True)


def run_all(programs, at_once):
    """Every program, `at_once` of them at a time, and each outcome shown."""
    with concurrent.futures.ThreadPoolExecutor(at_once) as pool:
        outcomes = []
        for ended in concurrent.futures.as_completed([pool.submit(run, program) for program in programs]):
            outcomes.append(ended.result())
            show(outcomes[-1])
    return outcomes


def run_again(outcomes):
    """The outcomes after each program that failed ran once more, alone, and how many passed then."""
    settled, named = [], []
    for outcome in outcomes:
        if not outcome.passed and not outcome.hung:
            print(f"== {outcome.program.name} failed among others and runs once more, alone", flush=True)
            again = run(outcome.program)
            show(again)
            if again.passed:
                tests = ", ".join(FAILED.findall(outcome.said)) or "no test by name"
                named.append(f"{outcome.program.name}: {tests}")
            outcome = again
        settled.append(outcome)
    if named:
        # One for all of them: GitHub shows ten of a step.
        print(f"::warning title=Passed only alone::{'%0A'.join(named)}", flush=True)
    return settled, len(named)


def report(outcomes, only_alone, how, failures):
    failed = [outcome for outcome in outcomes if not outcome.passed]
    passed, broken, ignored = map(sum, zip(*(outcome.counts() for outcome in outcomes)))
    programs = f"{len(outcomes)} programs, {len(failed)} failed, {only_alone} passed only alone"
    print(f"::notice title=Tests::{programs}; {passed} tests passed, {broken} failed, {ignored} ignored; {how}", flush=True)
    for outcome in failed:
        print(f"error: failed: {outcome.program.name}")
    if failures and failed:
        with open(failures, "a", encoding="utf-8", newline="\n") as log:
            log.writelines(f"{outcome.said}\n" for outcome in failed)
    return 1 if failed else 0


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--at-once", type=int, default=os.cpu_count())
    parser.add_argument("--failures")
    options, arguments = parser.parse_known_args()
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    programs = ask_cargo(arguments)
    documentation = Program("tests in the documentation", ("cargo", "test", *arguments, "--doc", "--no-fail-fast"), os.getcwd())
    began = time.monotonic()
    outcomes, only_alone = run_again(run_all([documentation, *in_order(programs)], options.at_once))
    how = f"{options.at_once} programs at a time, {(time.monotonic() - began) / 60:.1f} min"
    return report(outcomes, only_alone, how, options.failures)


if __name__ == "__main__":
    sys.exit(main())
