#!/usr/bin/env python3
"""Run at the top of a main checkout from before the move: changes everything that reads tools/m27/kext so that it works
with the folder as a submodule. Every replacement must find its text, so a main that has changed there stops here."""
import sys
from pathlib import Path

SENTENCE = "The drivers are missing (tools/m27/kext is empty). Run: git submodule update --init"
CHECKOUT = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1"


def edit(path, old, new, count=1):
    p = Path(path)
    s = p.read_text(encoding="utf-8")
    # there already (a tree that took some of it in by a merge or a copy): never twice
    if s.count(new) == count:
        return
    if s.count(old) != count:
        sys.exit(f"move-drivers: {path}: expected {count} of {old!r}, found {s.count(old)}")
    p.write_text(s.replace(old, new), encoding="utf-8")


def submodules(path, job):
    """checkout in one job of a workflow also fetches the submodule"""
    p = Path(path)
    s = p.read_text(encoding="utf-8")
    start = s.index(f"\n  {job}:\n")
    at = s.index(f"- uses: {CHECKOUT}\n", start) + len(f"- uses: {CHECKOUT}\n")
    rest = s[at:]
    if rest.startswith("        with:\n          submodules: true\n"):
        return
    if rest.startswith("        with:\n"):
        rest = "        with:\n          submodules: true\n" + rest[len("        with:\n"):]
    else:
        rest = "        with:\n          submodules: true\n" + rest
    p.write_text(s[:at] + rest, encoding="utf-8")


# ---- one clear sentence when the folder is empty -------------------------------------------------------------------
edit("tools/m27/r273/pipeline/config.sh", "# The build-time trust cache (",
     "# the drivers are a submodule (summythq/anathema-drivers) mounted at tools/m27/kext\n"
     f'need_kexts() {{ [ -f "$M27T/kext/README.md" ] || die "{SENTENCE}"; }}\n\n# The build-time trust cache (')
for script in ("70-stick.sh", "70-stick-portable.sh"):
    edit(f"tools/m27/r273/pipeline/{script}", '. "$(dirname "$0")/config.sh"\n', '. "$(dirname "$0")/config.sh"\nneed_kexts\n')
edit("tools/ci/build-kexts.sh", 'K=$(cd "$(dirname "$0")/../m27/kext" && pwd)\n',
     f'K=$(cd "$(dirname "$0")/../m27/kext" && pwd)\n[ -f "$K/README.md" ] || {{ echo "{SENTENCE}" >&2; exit 1; }}\n')
edit("tools/ci/kext-host-tests.sh", 'K=$(cd "$(dirname "$0")/../m27/kext" && pwd)\n',
     f'K=$(cd "$(dirname "$0")/../m27/kext" && pwd)\n[ -f "$K/README.md" ] || {{ echo "{SENTENCE}" >&2; exit 1; }}\n')
edit("tools/m27/virtio3d/build-vulkan.sh", 'repo=$(cd "$here/../../.." && pwd)\n',
     f'repo=$(cd "$here/../../.." && pwd)\n[ -f "$repo/tools/m27/kext/README.md" ] || {{ echo "{SENTENCE}" >&2; exit 1; }}\n')
edit("tools/release/engine-bundle.sh", 'commit=$(git -C "$repo" rev-parse HEAD)\n',
     f'commit=$(git -C "$repo" rev-parse HEAD)\n[ -f "$repo/tools/m27/kext/README.md" ] || {{ echo "{SENTENCE}" >&2; exit 1; }}\n')

Path("crates/anathema-core/build.rs").write_text('''//! The core embeds a licence text from the drivers, which are a submodule.
fn main() {
    let file = "../../tools/m27/kext/AnathemaACPIPlatform/acpica/LICENSE.BSD-3-Clause";
    println!("cargo:rerun-if-changed={file}");
    if !std::path::Path::new(file).is_file() {
        eprintln!("''' + SENTENCE + '''");
        std::process::exit(1);
    }
}
''')

HELPER = '''
/// A file of the pinned drivers (the submodule at tools/m27/kext).
fn kext(rel: &str) -> String {
    let path = format!("{}/../../tools/m27/kext/{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("''' + SENTENCE + ''' (no {path})"))
}
'''
MISMATCH = '"the pinned drivers (tools/m27/kext) do not match the loader: {}"'
t = "crates/anathema-xboot/tests/trustlist.rs"
edit(t, 'let c = include_str!("../../../tools/m27/kext/AnathemaAMFI/trustcache.c");', 'let c = kext("AnathemaAMFI/trustcache.c");')
edit(t, 'let h = include_str!("../../../tools/m27/kext/AnathemaAMFI/trustcache.h");', 'let h = kext("AnathemaAMFI/trustcache.h");')
edit(t, 'let build = include_str!("../../../tools/m27/kext/AnathemaAMFI/build.sh");', 'let build = kext("AnathemaAMFI/build.sh");')
edit(t, 'return \\"{text}\\";")));', 'return \\"{text}\\";")), ' + MISMATCH.format("trustcache.c lacks the text the loader looks for") + ");")
edit(t, 'uint8_t slot[];\\n};"));', 'uint8_t slot[];\\n};"), ' + MISMATCH.format("the slot's layout in trustcache.h") + ");")
edit(t, 'anx_tc_room"));', 'anx_tc_room"), ' + MISMATCH.format("the slot's room in AnathemaAMFI/build.sh") + ");")
edit(t, "\n/// The loader tells by this text whether", HELPER + "\n/// The loader tells by this text whether")
t = "crates/anathema-xboot/tests/acpi_and_patches.rs"
edit(t, 'let kext = include_str!("../../../tools/m27/kext/AnathemaAMFI/quarantine.c");', 'let kext = kext("AnathemaAMFI/quarantine.c");')
edit(t, '"#define ANX_NOTE_OFF 0xff0"));', '"#define ANX_NOTE_OFF 0xff0"), ' + MISMATCH.format("quarantine.c and the loader's mailbox") + ");")
if HELPER not in Path(t).read_text():
    Path(t).write_text(Path(t).read_text() + HELPER)
t = "crates/anathema-xboot/tests/patches_vs_kernel.rs"
edit(t, 'std::fs::read_to_string(&iface).unwrap_or_else(|e| panic!("cannot read {iface}: {e}"));', f'std::fs::read_to_string(&iface).unwrap_or_else(|e| panic!("{SENTENCE} (cannot read {{iface}}: {{e}})"));')
edit(t, 'assert!(iface.contains(&format!("#define {d}")), "{d}");', 'assert!(iface.contains(&format!("#define {d}")), ' + MISMATCH.format("amfi_iface.c has no {d}").replace("{}", "") + ");")
edit(t, 'assert!(policy.contains("#define ANX_SLOT_POLICY_SYSCALL (0x3a8 / 8)"));', 'assert!(policy.contains("#define ANX_SLOT_POLICY_SYSCALL (0x3a8 / 8)"), ' + MISMATCH.format("policy.c's slot") + ");")
t = "crates/anathema-media/tests/trustcache.rs"
edit(t, '    let k = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/m27/kext/AnathemaAMFI");\n',
     '    let k = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/m27/kext/AnathemaAMFI");\n'
     f'    assert!(k.join("trustcache.c").is_file(), "{SENTENCE}");\n')

# ---- what runs: a moved pin looks like one changed file ---------------------------------------------------------------
edit("tools/ci/changes.sh", "\tall=false\nfi\n", '''\tall=false
fi

# the drivers are a submodule: a new pin is one changed path, so look inside it. Not possible (the move itself, or a
# commit that was not fetched): everything runs.
if grep -qxE 'tools/m27/kext|\\.gitmodules' <<<"$files"; then
	old=$(git rev-parse -q --verify "$1:tools/m27/kext" || true)
	new=$(git rev-parse -q --verify HEAD:tools/m27/kext || true)
	if inside=$(git -C tools/m27/kext diff --name-only --no-renames "$old" "$new" 2>/dev/null); then
		files="$files
$(sed -n 's#^.#tools/m27/kext/&#p' <<<"$inside")"
	else
		all=true
	fi
fi
''')
edit("tools/ci/changes.sh", "only kexts '^tools/m27/kext/'", "only kexts '^tools/m27/kext(/|$)'")
edit("tools/ci/test-changes.sh", "got=$(GITHUB_OUTPUT= bash \"$H/changes.sh\" | grep -c", '''# the drivers as a submodule: what changed inside the new pin decides
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=protocol.file.allow GIT_CONFIG_VALUE_0=always
git reset -q --hard "$(git rev-list --max-parents=0 HEAD)"; git clean -qfdx
git init -q "$T.kext" && (cd "$T.kext" && git commit -q --allow-empty -m base)
git submodule -q add "$T.kext" tools/m27/kext 2>/dev/null; git commit -q -m mounted
(cd "$T.kext" && mkdir -p AnathemaEM && echo x >AnathemaEM/a.cpp && git add . && git commit -q -m change)
git -C tools/m27/kext pull -q; git commit -qam pin
got=$(GITHUB_OUTPUT= bash "$H/changes.sh" HEAD~1 | sed -n 's/=true$//p' | tr '\\n' ' ')
[ "${got% }" = "host kexts" ] || { echo "FAIL a new pin of the drivers: got '${got% }'" >&2; rc=1; }
rm -rf "$T.kext"
got=$(GITHUB_OUTPUT= bash "$H/changes.sh" | grep -c''')

# ---- workflows -------------------------------------------------------------------------------------------------------
for job in ("test", "kext-tests", "scripts"):
    submodules(".github/workflows/ci.yml", job)
edit(".github/workflows/ci.yml", "      - name: Startup partition check\n", "      - name: The source archive holds the drivers\n        run: tools/release/test-source-tarball.sh\n      - name: Startup partition check\n")
edit(".github/workflows/ci.yml", "git ls-files -z '*.sh'", "git ls-files --recurse-submodules -z '*.sh'")
edit(".github/workflows/ci.yml", '["git", "ls-files", "-z", "*.py"]', '["git", "ls-files", "--recurse-submodules", "-z", "*.py"]')
edit("tools/test_secure_boot_texts.py", '"ls-files", "-z"]', '"ls-files", "--recurse-submodules", "-z"]')
for job in ("changes", "mac"):
    submodules(".github/workflows/mac.yml", job)
submodules(".github/workflows/kext-nvclean.yml", "build")
p = Path(".github/workflows/kext-nvclean.yml")
s = p.read_text()
old = '''      - "tools/m27/kext/NVClean/**"
      - "tools/m27/kext/AnathemaMetalNub/**"
      - "tools/m27/kext/AnathemaAccel/AnaScanout.h"
      - "tools/m27/kext/AnathemaFB/AnaScanout.h"
'''
new = '      - "tools/m27/kext"\n      - ".gitmodules"\n'
if s.count(new) != 2:
    assert s.count(old) == 2, "kext-nvclean.yml: its paths have changed"
    p.write_text(s.replace(old, new))

# ---- releases carry the drivers ----------------------------------------------------------------------------------------
submodules(".github/workflows/release.yml", "package")
edit(".github/workflows/release.yml", "          cd ../release\n          sha256sum -- * > SHA256SUMS",
     '          cd ..\n          tools/release/source-tarball.sh "release/anathema-$version-source.tar.gz"\n          cd release\n          sha256sum -- * > SHA256SUMS')
submodules(".github/workflows/installer-release.yml", "draft")
edit(".github/workflows/installer-release.yml", "          cd release\n          ls Anathema-* > /dev/null",
     '          # the whole source, drivers included: what GitHub offers by itself leaves submodules out\n'
     '          src/tools/release/source-tarball.sh "release/anathema-source-$VERSION.tar.gz"\n'
     "          cd release\n          ls Anathema-* > /dev/null")
edit(".github/workflows/installer-release.yml", "sha256sum -- Anathema-* > ../SHA256SUMS", "sha256sum -- Anathema-* anathema-source-* > ../SHA256SUMS")

# ---- documents ----------------------------------------------------------------------------------------------------------
edit("AGENTS.md", "- `tools/m27/kext`: our own kexts and third-party driver patches.\n",
     "- `tools/m27/kext`: our own kexts and third-party driver patches. A submodule, [summythq/anathema-drivers](https://github.com/summythq/anathema-drivers): after a clone or a pull, `git submodule update --init`. A change there is a pull request in that repository first, then a new pin here.\n")
edit("CONTRIBUTING.md", "## Quick start\n", '''## Quick start

The drivers in `tools/m27/kext` are their own repository, [anathema-drivers](https://github.com/summythq/anathema-drivers), mounted as a submodule:

```sh
git clone --recurse-submodules https://github.com/summythq/anathema
# in a clone you already have:
git pull && { [ ! -d tools/m27/kext ] || [ -e tools/m27/kext/.git ] || mv tools/m27/kext ../kext-leftovers; } && git submodule update --init
```

The first time after the drivers moved, that keeps what an old checkout leaves in the folder (build output, your own
files) in `../kext-leftovers` instead of deleting it. Every worktree needs `git submodule update --init` once. To go
back to a branch from before the move: `git submodule deinit -f tools/m27/kext`, then switch.

To change a driver, commit inside `tools/m27/kext` on a branch and open the pull request in anathema-drivers. After it is merged, the new pin is committed here with `git add tools/m27/kext`.

If your branch is from before the drivers moved, `tools/release/move-branch.py` splits it for you.
''')
p = Path("THIRD_PARTY.md")
head, sep, rest = p.read_text(encoding="utf-8").partition("\n## ")
assert sep, "THIRD_PARTY.md has no sections"
if "[anathema-drivers](" not in head:
    p.write_text(head + "\nThe drivers in `tools/m27/kext` come from the [anathema-drivers](https://github.com/summythq/anathema-drivers) repository, mounted there as a submodule. The paths below are the mounted ones. Each keeps the licence named here and in its own folder.\n" + sep + rest, encoding="utf-8")
edit("docs/release-checklist.md", "## Withdrawing a version\n", """## The drivers

`tools/m27/kext` is a submodule. A release has to stay buildable from its tag.

- [ ] The pinned commit is on the `main` of [anathema-drivers](https://github.com/summythq/anathema-drivers) (never
      force push that branch), and it gets a tag there:
      `git -C tools/m27/kext tag anathema-X.Y.Z && git -C tools/m27/kext push origin anathema-X.Y.Z`
- [ ] The release carries the whole source with the drivers in it: `tools/release/source-tarball.sh OUT.tar.gz` (the
      release workflows do it). The "Source code" links GitHub adds by itself leave the drivers out.

## Withdrawing a version
""")
