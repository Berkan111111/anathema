# Testing the wired network on your PC

For anyone with a Realtek 2.5 or 5 gigabit port (RTL8125, RTL8126). Our driver, AnathemaRGE, has only run on an emulated
card so far: **nobody has confirmed it on a real board yet**, and your result decides whether we may say it works.
The same steps help for any other wired card.

## Trying a new driver on an installed system

You don't have to reinstall. The driver sits in one file on the boot partition (the kernel collection, `xkc.bin`), and
Anathema's loader can use another one **for a single start**. If that start hangs or crashes, hold the power button: the
next start is back on the old file by itself. macOS and your files are not touched.

The new collection holds Apple's own drivers next to ours, so we can't send it to you: a small program makes it on your
side. You need another computer, or another system on the same PC, with internet (it downloads about 240 MB), and a USB
drive.

1. **On the computer with internet**, unpack the kit we gave you, open a terminal in its folder and run
   `./anathema-core collection --out .` (Windows: `anathema-core.exe collection --out .`). After a few minutes there is a
   file `xkc-try.bin`. Copy it and `try-driver.sh` to the USB drive.
2. **In macOS on the PC**, plug the USB drive in, open Terminal and run this with the drive's name in place of `USB`:

   ```sh
   sudo sh /Volumes/USB/try-driver.sh
   ```

   It says "ready". If it says anything else, nothing was changed: send us the text.
3. **Restart**, and do the test below. Take a photo if the screen stops.
4. **If the network works** and you want to keep it, run it once more in that same session, then restart:

   ```sh
   sudo sh /Volumes/USB/try-driver.sh keep
   ```

   To go back later: the same line with `undo`. If you do nothing, the next start is on the old driver again.

## The test

You need a cable to a router, and about ten minutes. Open Terminal in macOS and paste each line.

1. **Which driver took the card.** Do this within a minute of logging in: the kernel's message buffer is small, and the
   driver's first lines drop out of it soon after the desktop appears.

   ```sh
   sudo dmesg | grep -E "AnathemaRGE|rl::" | head -40
   ioreg -r -c AnathemaRGE -l -w0 | grep -E "IOModel|IOLinkSpeed|IOLinkStatus"
   ```

   The second line works at any time. Good: `"IOModel" = "RTL8125B"` and `"IOLinkSpeed" = 2500000000` (your speed depends
   on the router). No output from it means our driver isn't in your build or left the card alone. No lines from `dmesg`
   mean nothing by themselves.

2. **Address and speed**

   ```sh
   ifconfig en0 | grep -E "ether|inet |media|status"; ping -c 20 1.1.1.1 | tail -2; networkQuality
   ```

3. **Pull the cable for ten seconds and put it back.** The network should be back within about ten seconds.

   ```sh
   sudo dmesg | grep AnathemaRGE | tail -5
   ```

4. **Load.** Download something large (a few GB) and keep using the PC. Then:

   ```sh
   netstat -I en0 -b | head -2; sudo dmesg | grep -E "watchdog|no MSI|polling" | tail
   ```

5. **Sleep and wake**, if your PC sleeps: wait a minute after waking it, then repeat step 2.

**Send us** the text of steps 1 to 5, your board's name, and whether the port works in Windows or Linux. If en0 is missing,
send this too:

```sh
ioreg -l -w0 -r -c IOPCIDevice | grep -E '"(vendor-id|device-id|revision-id|subsystem-id|IOName)"'; kextstat | grep -iE "rge|EthernetRL"
```

The output holds your card's MAC address (`ether ...`, and in the driver's own line). Replace its last six digits if you
post it in public.
