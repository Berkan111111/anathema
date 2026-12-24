
## What is where

- `drivers/`: what people send in. Read [CONTRIBUTING.md](../CONTRIBUTING.md).
- Everything else at the top (`Anathema*`, `AnxWiFi80211`, `NVClean`, `shared`, `portable`, `tests`, `thirdparty-net`):
  the drivers Anathema ships with. The [main repository](https://github.com/summythq/anathema) mounts this repository
  as a submodule at `tools/m27/kext`, and their [notes](../README.md) are written from there.

To work on one of those, clone the main repository with `--recurse-submodules` and edit it in `tools/m27/kext`.
