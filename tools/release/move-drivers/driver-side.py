#!/usr/bin/env python3
"""Run in the drivers' clone, on the merge of its main and the history of tools/m27/kext: makes the two fit together.
Safe to run again on a repository that has had the move."""
import subprocess
import sys
from pathlib import Path

repo, templates, gpl = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])


def git(*a, **k):
    return subprocess.run(["git", "-C", str(repo), *a], check=True, stdout=subprocess.PIPE, **k).stdout


def put(rel, data):
    (repo / rel).parent.mkdir(parents=True, exist_ok=True)
    (repo / rel).write_bytes(data)
    git("add", "-f", rel)


first = not (repo / ".github/README.md").exists()
if first:
    # today's paths win: README.md at the top is the kext folder's. GitHub shows .github/README.md before it.
    old = git("show", "origin/main:README.md").decode()
    for name in ("CONTRIBUTING.md", "SECURITY.md", "LICENSE"):
        old = old.replace(f"]({name})", f"](../{name})")
    put(".github/README.md", (old + (templates / "about.md").read_text()).encode())
    put("README.md", git("show", "MERGE_HEAD:README.md"))
    # one .gitignore: the list here and the kext folder's
    ours = git("show", "origin/main:.gitignore").decode().splitlines()
    theirs = git("show", "MERGE_HEAD:.gitignore").decode().splitlines()
    put(".gitignore", ("\n".join(ours + [""] + [l for l in theirs if l not in ours]) + "\n").encode())
put(".github/CODEOWNERS", (templates / "CODEOWNERS").read_bytes())
put(".github/workflows/kexts.yml", (templates / "kexts.yml").read_bytes())
put(".gitattributes", (templates / "gitattributes").read_bytes())
put("thirdparty-net/NOTICE.md", (templates / "thirdparty-net-NOTICE.md").read_bytes())
put("thirdparty-net/LICENSE", gpl.read_bytes())
