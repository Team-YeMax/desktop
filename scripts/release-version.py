import os
import re
import subprocess
import tomllib
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], text=True, encoding="utf-8").strip()


def version(manifest):
    value = tomllib.loads(manifest)["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", value):
        raise ValueError(f"Expected X.Y.Z in Cargo.toml, got {value}")
    return tuple(map(int, value.split(".")))


def release_tag(before):
    current = version(Path("Cargo.toml").read_text(encoding="utf-8"))
    if before.strip("0") and git("ls-tree", "--name-only", before, "--", "scripts/release-version.py"):
        previous = version(git("show", f"{before}:Cargo.toml"))
        if current <= previous:
            return None

    tags = git("ls-remote", "--refs", "--tags", "origin", "refs/tags/v*")
    for ref in tags.splitlines():
        match = re.fullmatch(r"refs/tags/v([0-9]+\.[0-9]+\.[0-9]+)", ref.split()[-1])
        if match and current <= tuple(map(int, match[1].split("."))):
            return None
    return "v" + ".".join(map(str, current))


if __name__ == "__main__":
    tag = release_tag(os.environ["BEFORE"])
    if tag:
        print(f"Building {tag}")
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            print(f"tag={tag}", file=output)
    else:
        print("No new Desktop version. Skipping builds.")
