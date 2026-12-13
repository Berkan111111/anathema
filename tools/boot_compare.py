#!/usr/bin/env python3
"""Compare selected settings from two xboot logs without printing raw boot arguments."""

import argparse
from pathlib import Path
import re


def field(lines, prefix):
    return next((line[len(prefix):].strip() for line in lines if line.startswith(prefix)), None)


def numeric_args(command):
    # Match the decimal u32 options saved by xboot's boot_context.
    values = dict.fromkeys(("cpus", "anfb", "serial"), "unset" if command is not None else "unknown")
    for token in (command or "").split():
        key, _, value = token.partition("=")
        if key in values and re.fullmatch(r"\+?[0-9]{1,10}", value) and int(value) <= 0xffffffff:
            values[key] = str(int(value))
    return values


def framebuffer(value):
    direct = re.fullmatch(r"([0-9]+x[0-9]+ stride [0-9]+ at 0x[0-9a-f]+)(?: \(passed to kernel\))?", value or "")
    if direct:
        return direct[1]
    if value and ("BltOnly" in value or "NOT passed" in value or value.startswith("no graphics output")):
        return "none"
    return "unknown"


def read_boot(text):
    lines = text.splitlines()
    if not lines or lines[0] != "anathema-xboot boot log":
        raise ValueError("expected an xboot log")
    complete = lines[-1] == "leaving boot services next"
    command = field(lines, "command line:")
    video = field(lines, "framebuffer:")
    settings = numeric_args(command)
    settings["-v"] = "unknown" if command is None else ("yes" if "-v" in command.split() else "no")
    settings["framebuffer"] = framebuffer(video)
    warnings = []
    if not complete:
        warnings.append("missing final loader line, log may be incomplete")
    if "BltOnly" in (video or ""):
        warnings.append("BltOnly mode, no direct framebuffer for early kernel text")
    if field(lines, "LOG AREA OFF:") is not None:
        warnings.append("kernel log, checkpoints and reset hooks disabled")
    # The kext collection path names the stable file even when the trial was used.
    for name in ("xargs-try.txt", "xkc-try.bin"):
        path = "\\anathema\\" + name
        used = field(lines, "TEST BOOT: " + path + " (") is not None
        settings[name.split(".")[0]] = "yes" if used else ("no" if complete else "unknown")
        if field(lines, "test boot: " + path + " NOT used") is not None:
            warnings.append(name + " was rejected, stable file used")
    return settings, warnings


def compare(baseline, trial):
    before, first_notes = read_boot(baseline)
    after, second_notes = read_boot(trial)
    rows = ["Setting       Baseline -> Trial"]
    for key, old in before.items():
        new = after[key]
        rows.append(f"{key:<13} {old} -> {new}" if old != new else f"{key:<13} {old} (both)")
    for label, notes in (("Baseline", first_notes), ("Trial", second_notes)):
        rows.extend(f"{label} warning: {note}" for note in notes)
    return "\n".join(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path, help="reference boot.log")
    parser.add_argument("trial", type=Path, help="boot-try.log or another boot.log")
    args = parser.parse_args()
    try:
        print(compare(args.baseline.read_text(encoding="utf-8-sig"), args.trial.read_text(encoding="utf-8-sig")))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
