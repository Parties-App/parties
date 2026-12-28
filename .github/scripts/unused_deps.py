"""Removes from target/debug what the given commands of cargo do not use:
`python3 unused_deps.py "<command>" ["<command>" ...]`, each without the word
`cargo`, in the folder of the workspace.

A build that began with the compiled dependencies of another Cargo.lock has both
sets on the disk, and deps-cache.sh would keep both. Cargo is asked after its
own build, so it compiles nothing and only names what it uses:
https://doc.rust-lang.org/cargo/reference/external-tools.html#json-messages

Everything cargo compiles has a hash, which is in the names of its files in
`deps` and of its folders in `build` and `.fingerprint`. Of an executable of the
workspace cargo names only the copy without the hash, so such a package stays as
a whole. An answer that does not fit this removes nothing.

Writes `removed=true` to $GITHUB_OUTPUT when something was there to remove and
all of it is gone: what is kept for this Cargo.lock is then to be replaced.
"""

import json
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys

BUILT = pathlib.Path("target/debug")
# The state first: without it cargo takes a file that is left for one to build.
FOLDERS = (".fingerprint", "build", "deps")
# Before the first dot: `serde-<hash>`, `libserde-<hash>.rmeta`,
# `app-<hash>.app.<other hash>-cgu.0.rcgu.o`.
HASH = re.compile(r"-([0-9a-f]{16})(?=\.|$)")
TITLE = "title=Compiled dependencies"


def ask(command):
    """What cargo says about a build, one object for each message."""
    words = shlex.split(command)
    end = words.index("--") if "--" in words else len(words)
    words.insert(end, "--message-format=json")
    answer = subprocess.run(["cargo", *words], stdout=subprocess.PIPE, encoding="utf-8", check=True).stdout
    messages = [json.loads(line) for line in answer.split("\n") if line.startswith("{")]
    if not any(message["reason"] == "build-finished" and message["success"] for message in messages):
        raise ValueError(f"cargo did not say that it finished `{command}`")
    return messages


def hash_in(path):
    """The hash of `deps/<file>`, `build/<folder>/<file>` or `build/<folder>/out`."""
    parts = re.split(r"[\\/]", path)
    if parts[-2:-1] == ["deps"]:
        found = HASH.search(parts[-1])
    elif parts[-3:-2] == ["build"]:
        found = HASH.search(parts[-2])
    else:
        return None
    return found and found[1]


def package_name(package_id):
    """`<kind>+<address>#<name>@<version>`, or `<address>/<name>#<version>`."""
    address, _, fragment = package_id.partition("#")
    name, at, _ = fragment.rpartition("@")
    return name if at else address.partition("?")[0].rstrip("/").rpartition("/")[2]


def used_hashes(messages, compiled):
    """The hashes that stay, of those in `compiled`: hash to name of the package."""
    named, whole = set(), set()
    for message in messages:
        if message["reason"] == "compiler-artifact":
            paths = message["filenames"]
        elif message["reason"] == "build-script-executed":
            paths = [message["out_dir"]]
        else:
            continue
        found = {hash_in(path) for path in paths} - {None}
        named |= found
        if not found:
            whole.add(package_name(message["package_id"]))
    if not named:
        raise ValueError("cargo named nothing that it compiled")
    unknown = (named - compiled.keys()) | (whole - set(compiled.values()))
    if unknown:
        raise ValueError(f"cargo named what is not in {BUILT}/.fingerprint: {', '.join(sorted(unknown)[:5])}")
    return named | {key for key, package in compiled.items() if package in whole}


def hashed(folder):
    """The entries with a hash in their names, and the hash of each."""
    entries = ((entry, HASH.search(entry.name)) for entry in (BUILT / folder).iterdir())
    return [(entry, found[1]) for entry, found in entries if found]


def size(entry):
    files = (pathlib.Path(at) / name for at, _, names in os.walk(entry) for name in names)
    return sum(file.lstat().st_size for file in (files if entry.is_dir() else [entry]))


def unused(commands):
    """What is to go, the state of cargo first."""
    messages = [message for command in commands for message in ask(command)]
    compiled = {key: entry.name[: -len(key) - 1] for entry, key in hashed(".fingerprint")}
    stays = used_hashes(messages, compiled)
    return [entry for folder in FOLDERS for entry, key in hashed(folder) if key not in stays]


def remove(entries):
    """The bytes that were in them."""
    freed = 0
    for entry in entries:
        freed += size(entry)
        if entry.is_dir():
            shutil.rmtree(entry)
        else:
            entry.unlink()
    return freed


def main(commands):
    try:
        entries = unused(commands)
    # Whatever it is: the build is good, and only its disk stays fuller.
    except Exception as error:
        reason = " ".join(f"{type(error).__name__}: {error}".split())
        print(f"::warning {TITLE}::nothing was removed of what this build does not use: {reason}")
        return
    try:
        freed = remove(entries)
    except OSError as error:
        print(f"::warning {TITLE}::not all was removed of what this build does not use: {error}")
        return
    print(f"::notice {TITLE}::removed {freed / 1e6:.1f} MB that this build does not use, {len(entries)} files and folders")
    if entries and "GITHUB_OUTPUT" in os.environ:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            output.write("removed=true\n")


if __name__ == "__main__":
    main(sys.argv[1:])
