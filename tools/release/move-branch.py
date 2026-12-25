#!/usr/bin/env python3
"""Carries a branch from before the drivers moved over to the two repositories, by path and keeping its history.

  tools/release/move-branch.py --drivers CLONE --branch REF --name NEW_BRANCH [--new REF] [--old REF]

Run it in a clone of the main repository that has REF. CLONE is a clone of the drivers (any address, a private one too).
--new is the main to end up on (default origin/main), one that has the move. --old is the last main before the move
(default: found from --new). It only reads and writes these two clones and pushes nothing.

Every commit of the branch is split by path: tools/m27/kext goes to the drivers, the rest stays. A commit with both
becomes two with the same author, date and message, and one line naming the commit they were split from. The main half
pins the drivers' half. Merges stay merges. At the end --new is merged into both, and the result is checked file by
file against the branch. The list of which commit became which is written to NEW_BRANCH.map in the current folder."""
import argparse
import os
import subprocess
import sys
import tempfile

FOLDER = "tools/m27/kext"

p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
p.add_argument("--drivers", required=True)
p.add_argument("--branch", required=True)
p.add_argument("--name", required=True)
p.add_argument("--new", default="origin/main")
p.add_argument("--old")
a = p.parse_args()


def fail(text):
    sys.exit(f"move-branch: {text}")


def git(*args, env=None, data=None, repo=None, ok=False):
    cmd = ["git"] + (["-C", repo] if repo else []) + list(args)
    r = subprocess.run(cmd, input=data, env={**os.environ, **(env or {})}, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode and not ok:
        fail(f"{' '.join(cmd)}: {r.stderr.decode(errors='replace').strip()}")
    return r if ok else r.stdout.decode(errors="surrogateescape").strip()


def rev(name, repo=None):
    return git("rev-parse", "--verify", "-q", name, repo=repo)


def ancestor(x, y):
    return git("merge-base", "--is-ancestor", x, y, ok=True).returncode == 0


def kind(commit):
    """what the folder is in a commit: tree, or commit (the submodule, whose object may not be here)"""
    out = git("ls-tree", commit, "--", FOLDER).split()
    return out[1] if out else None


new = rev(a.new + "^{commit}")
branch = rev(a.branch + "^{commit}")
if kind(new) != "commit":
    fail(f"{a.new} does not have the move yet")
if a.old:
    old = rev(a.old + "^{commit}")
else:
    # along the main line only: once the move is merged, that is the merge, and its first parent the last main before
    moved = git("log", "--first-parent", "--diff-filter=A", "--format=%H", new, "--", ".gitmodules").split()
    if not moved:
        fail("cannot tell which commit moved the drivers, give --old")
    old = rev(moved[-1] + "^1")
if kind(branch) != "tree":
    fail(f"{a.branch} has the move already")
gitmodules = rev(f"{new}:.gitmodules")
new_pin = rev(f"{new}:{FOLDER}")
drivers = os.path.abspath(a.drivers)
if git("cat-file", "-e", f"{new_pin}^{{commit}}", ok=True).returncode:
    if git("fetch", "-q", drivers, new_pin, ok=True).returncode:
        fail(f"{drivers} does not have {new_pin}, the drivers the new main pins. Fetch them there first.")

splits = {}
# one split of the old main's history, then each commit of the branch's fork points is looked up in it
everything = None


def key_of(commit, tree):
    return git("show", "-s", "--format=%an%x00%ae%x00%ad%x00%cn%x00%ce%x00%cd%x00%B", commit) + "\0" + tree


def split_of(commit):
    """the drivers' history up to a commit of the old main, as the move made it"""
    global everything
    if commit in splits:
        return splits[commit]
    if everything is None:
        print("splitting the old main's history (a minute or two)", flush=True)
        tip = git("subtree", "split", f"--prefix={FOLDER}", old)
        everything = {}
        log = git("log", "--format=%H%x00%T%x00%an%x00%ae%x00%ad%x00%cn%x00%ce%x00%cd%x00%B%x01", tip)
        for entry in log.split("\x01"):
            if entry.strip():
                sha, tree, rest = entry.lstrip("\n").split("\0", 2)
                everything[rest.rstrip("\n") + "\0" + tree] = sha
    tree = rev(f"{commit}:{FOLDER}")
    last = git("log", "-1", "--format=%H", commit, "--", FOLDER)
    found = everything.get(key_of(last, tree).replace("\n\0", "\0"))
    if not found:
        print(f"splitting the history up to {commit[:9]} (a minute or two)", flush=True)
        found = git("subtree", "split", f"--prefix={FOLDER}", commit)
    splits[commit] = found
    return found


index = tempfile.mkdtemp() + "/index"


def with_tree(commit, pin):
    """the commit's tree with the folder replaced by the submodule at pin (None: taken out)"""
    env = {"GIT_INDEX_FILE": index}
    git("read-tree", commit, env=env)
    git("rm", "-r", "-q", "-f", "--cached", FOLDER, env=env, ok=True)
    if pin:
        git("update-index", "--add", "--cacheinfo", f"160000,{pin},{FOLDER}", env=env)
        git("update-index", "--add", "--cacheinfo", f"100644,{gitmodules},.gitmodules", env=env)
    return git("write-tree", env=env)


rest_cache = {}


def rest_of(commit):
    """everything of a commit but the folder"""
    if commit not in rest_cache:
        rest_cache[commit] = with_tree(commit, None)
    return rest_cache[commit]


def commit_like(original, tree, parents, note):
    raw = subprocess.check_output(["git", "cat-file", "commit", original])
    head, _, message = raw.partition(b"\n\n")
    env = {}
    for line in head.split(b"\n"):
        kind, _, value = line.partition(b" ")
        if kind in (b"author", b"committer"):
            who, _, when = value.rpartition(b"> ")
            name, _, mail = who.rpartition(b" <")
            k = kind.decode().upper()
            env[f"GIT_{k}_NAME"] = name.decode(errors="surrogateescape")
            env[f"GIT_{k}_EMAIL"] = mail.decode(errors="surrogateescape")
            env[f"GIT_{k}_DATE"] = when.decode()
    if note:
        message = message.rstrip(b"\n") + b"\n\n" + note.encode() + b"\n"
    args = ["commit-tree", tree]
    for q in parents:
        args += ["-p", q]
    return git(*args, env=env, data=message)


def reduce(parents):
    out = []
    for q in dict.fromkeys(parents):
        if not any(q != r and ancestor(q, r) for r in parents):
            out.append(q)
    return out


commits = [line.split() for line in git("rev-list", "--topo-order", "--reverse", "--parents", f"{old}..{branch}").splitlines()]
if not commits:
    fail("the branch has no commits of its own")
ours = {c[0] for c in commits}
kext, main, table = {}, {}, []
for commit, *parents in commits:
    for q in parents:
        if q not in ours and q not in kext:
            kext[q] = split_of(q)
            main[q] = q
    tree = rev(f"{commit}:{FOLDER}")
    changes_kext = all(rev(f"{q}:{FOLDER}") != tree for q in parents)
    changes_rest = all(rest_of(q) != rest_of(commit) for q in parents)
    note = None
    if changes_kext and changes_rest and len(parents) == 1:
        note = f"Split from {commit}: {FOLDER} is in anathema-drivers, the rest in anathema."
    kp = reduce([kext[q] for q in parents])
    if len(kp) == 1 and rev(f"{kp[0]}^{{tree}}") == tree:
        kext[commit] = kp[0]
    else:
        kext[commit] = commit_like(commit, tree, kp, note)
    mp = reduce([main[q] for q in parents])
    if len(mp) == 1 and rest_of(mp[0]) == rest_of(commit):
        main[commit] = mp[0]
    else:
        main[commit] = commit_like(commit, with_tree(commit, kext[commit]), mp, note)
    table.append(f"{commit} main={main[commit] if main[commit] not in (q for q in parents) and main[commit] not in [main[q] for q in parents] else '-'} drivers={kext[commit] if kext[commit] not in [kext[q] for q in parents] else '-'}")

tip_kext, tip_main = kext[branch], main[branch]


def merge(ours_, theirs, fork=None):
    """tree of a merge and the paths that conflict"""
    # no rename detection: the move itself would look like renames, and a file that left the folder like a conflict
    r = git("-c", "merge.renames=false", "merge-tree", "--write-tree", "--no-messages", "--name-only", *([f"--merge-base={fork}"] if fork else []), ours_, theirs, ok=True)
    lines = r.stdout.decode().split("\n")
    if r.returncode not in (0, 1):
        fail(r.stderr.decode())
    return lines[0], [x for x in lines[1:] if x]


who = {"GIT_COMMITTER_NAME": git("config", "user.name"), "GIT_COMMITTER_EMAIL": git("config", "user.email")}
# the drivers: the branch with what the new main pins
kext_conflicts = []
if ancestor(tip_kext, new_pin):
    final_kext = new_pin
elif ancestor(new_pin, tip_kext):
    final_kext = tip_kext
else:
    tree, kext_conflicts = merge(new_pin, tip_kext)
    # real conflicts are a person's to settle: the branch is split all the same, and left unmerged
    final_kext = tip_kext if kext_conflicts else git("commit-tree", tree, "-p", new_pin, "-p", tip_kext, data=f"merge {a.branch.split('/')[-1]} with the drivers of the new main\n".encode())
# the main repository: the branch with the new main, the pin chosen above
# against the last commit of the old main that the branch has
fork = git("merge-base", old, branch)
tree, conflicts = merge(new, tip_main, fork)
other = [c for c in conflicts if c != FOLDER and not c.startswith(FOLDER + "~")]
env = {"GIT_INDEX_FILE": index}
if other or kext_conflicts:
    # the branch and the new main changed the same lines: split, but leave that merge to a person
    final_main = tip_main
else:
    git("read-tree", tree, env=env)
    git("rm", "-r", "-q", "-f", "--cached", FOLDER, env=env, ok=True)
    for extra in git("ls-files", f"{FOLDER}~*", env=env).split():
        git("rm", "-q", "-f", "--cached", extra, env=env)
    git("update-index", "--add", "--cacheinfo", f"160000,{final_kext},{FOLDER}", env=env)
    final_main = git("commit-tree", git("write-tree", env=env), "-p", new, "-p", tip_main, data=f"merge {a.branch.split('/')[-1]} with the new main, and pin its drivers\n".encode())

# ---- the check, by blob hashes ---------------------------------------------------------------------------------------


def files(commit, path=None):
    out = git("ls-tree", "-r", "-z", commit, *([path] if path else []))
    return {e.split("\t", 1)[1]: e.split("\t", 1)[0] for e in out.split("\0") if e}


base = fork
was, has, got = files(base), files(branch), files(final_main)
newer = was if other or kext_conflicts else files(new)
k_was = files(f"{base}:{FOLDER}")
k_has = files(f"{branch}:{FOLDER}")
k_got = files(final_kext)
wrong, merged = [], []
for path in sorted(set(was) | set(has)):
    if path.startswith(FOLDER + "/") or was.get(path) == has.get(path):
        continue
    if got.get(path) != has.get(path):
        # changed on the new main too (or by the move): merged, not copied
        (merged if newer.get(path) != was.get(path) else wrong).append(path)
k_newer = k_was if kext_conflicts else files(new_pin)
for path in sorted(set(k_was) | set(k_has)):
    if k_was.get(path) != k_has.get(path) and k_got.get(path) != k_has.get(path):
        (merged if k_newer.get(path) != k_was.get(path) else wrong).append(f"{FOLDER}/{path}")
if wrong:
    fail("the result differs from the branch in: " + ", ".join(wrong))

git("update-ref", f"refs/heads/{a.name}", final_main)
git("update-ref", "refs/move-branch/drivers", final_kext)
git("fetch", "-q", os.getcwd(), "refs/move-branch/drivers", repo=drivers)
git("update-ref", f"refs/heads/{a.name}", final_kext, repo=drivers)
git("update-ref", "-d", "refs/move-branch/drivers")
with open(a.name.replace("/", "-") + ".map", "w") as f:
    f.write("\n".join(table) + "\n")
split_pairs = sum(1 for t in table if "main=-" not in t and "drivers=-" not in t)
print(f"{len(commits)} commits of {a.branch}: {split_pairs} in both repositories")
print(f"main:    branch {a.name} at {final_main}")
print(f"drivers: branch {a.name} at {final_kext} in {drivers}")
if merged:
    print("changed on both sides and merged, look at these: " + ", ".join(merged))
print("every other file of the branch is in one of the two, hash for hash")
if other:
    print("NOT merged with the new main, it has real conflicts in: " + ", ".join(other))
    print(f"  git checkout {a.name} && git -c merge.renames=false merge {a.new}      # settle those files; for {FOLDER} then:")
    print(f"  git update-index --cacheinfo 160000,{final_kext},{FOLDER} && git commit")
if kext_conflicts:
    print("drivers NOT merged with the new main, real conflicts in: " + ", ".join(kext_conflicts))
    print(f"  in {drivers}: git checkout {a.name} && git merge {new_pin}, then pin the result in the main branch")
if other or kext_conflicts:
    sys.exit(2)
