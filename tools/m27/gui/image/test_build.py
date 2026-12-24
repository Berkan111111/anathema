#!/usr/bin/env python3
"""Tests of build.sh that need no build: its packing part runs with stand-ins for the compilers."""
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent

# cargo: leaves a file where the real one would leave the EFI programs
CARGO = """#!/bin/sh
d=$CARGO_TARGET_DIR/x86_64-unknown-uefi/release
mkdir -p "$d"
echo menu > "$d/anathema-start-menu.efi"
echo stub > "$d/anathema-stub.efi"
"""
MKSQUASHFS = '#!/bin/sh\necho pack > "$2"\n'


class FreshFolder(unittest.TestCase):
    def test_the_first_build_packs_the_start_menu(self):
        # an image without it installs on an empty drive and fails, at the very end, beside another system
        text = (HERE / "build.sh").read_text()
        packing = text[text.index('say "the firmware pack"'):text.index("base_cmdline=")]
        with tempfile.TemporaryDirectory() as d:
            work = Path(d)
            for sub in ("bin", "stage/ours/etc/anathema", "stage/pack", "dist", "out/images"):
                (work / sub).mkdir(parents=True)
            for name, script in (("cargo", CARGO), ("mksquashfs", MKSQUASHFS)):
                (work / "bin" / name).write_text(script)
                (work / "bin" / name).chmod(0o755)
            for name in ("rootfs.cpio", "bzImage"):
                (work / "out/images" / name).write_bytes(b"")
            head = 'set -euo pipefail\nsay() { :; }\nstage=$work/stage dist=$work/dist out=$work/out jobs=1\n'
            env = {**os.environ, "PATH": f"{work}/bin:{os.environ['PATH']}", "work": d, "repo": str(HERE.parents[3])}
            subprocess.run(["bash", "-c", head + packing], env=env, check=True)
            cpio = subprocess.run(["zstd", "-dcq", work / "dist/initramfs.img"], stdout=subprocess.PIPE, check=True).stdout
            names = subprocess.run(["cpio", "-it", "--quiet"], input=cpio, stdout=subprocess.PIPE, check=True).stdout.decode().split()
        self.assertIn("usr/share/anathema/start-menu.efi", names)


if __name__ == "__main__":
    unittest.main()
