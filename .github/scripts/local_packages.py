"""What the building jobs of a release hand over, made up for test_depot.py: files
that say which channel they were made for, as an installer and a disk image do,
and are nothing else.
"""

import json
import re
import subprocess

from local_depot import ROOT

# How the packages of a release end that go into Depot, and what each is built for.
ENDS = {
    "windows-x86_64-setup.exe": "x86_64-pc-windows-msvc",
    "macos-arm64.dmg": "aarch64-apple-darwin",
    "macos-x86_64.dmg": "x86_64-apple-darwin",
}


def build():
    """The release command, and what makes packages for a test."""
    command = ["cargo", "build", "--locked", "-p", "parties-release", "--bins", "--examples"]
    command += ["--message-format", "json-render-diagnostics"]
    done = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, encoding="utf-8", check=True)
    messages = [json.loads(line) for line in done.stdout.splitlines()]
    programs = {one["target"]["name"]: one["executable"] for one in messages if one.get("executable")}
    return programs["parties-release"], programs["stand_in_package"]


def make(stand_in, folder, version, channel):
    """The packages and the bills of materials, into a new folder."""
    folder.mkdir()
    for end, target in ENDS.items():
        subprocess.run([stand_in, folder / f"Parties-{version}-{end}", channel], check=True)
        (folder / f"parties-{version}-{target}.cdx.json").write_text("{}", encoding="ascii")
    (folder / f"parties-setup-{version}-{ENDS['windows-x86_64-setup.exe']}.cdx.json").write_text("{}")
    return folder


def named_in(manifest):
    """The packages a manifest offers."""
    return re.findall(r"(?m)^package \S+ \d+ [0-9a-f]{64} (\S+)$", manifest.decode())
