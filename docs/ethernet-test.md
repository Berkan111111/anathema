# Testing the wired network on your PC

For anyone with a Realtek 2.5 or 5 gigabit port (RTL8125, RTL8126). Our driver, AnathemaRGE, has only run on an emulated
card so far: **nobody has confirmed it on a real board yet**, and your result decides whether we may say it works.
The same steps help for any other wired card.

You need a cable to a router, and about ten minutes. Open Terminal in macOS and paste each line.

1. **Which driver took the card**

   ```sh
   sudo dmesg | grep -E "AnathemaRGE|rl::" | head -40
   ```

   Good: `AnathemaRGE: 10ec:8125 ... supported`, then `RTL8125B (rev 0x64100000), ..., MSI` and `link up, 2500 Mbit/s full duplex`
   (your speed depends on the router). `rl::start(270): err 0xe00002c7` alone means only Apple's driver is there, which
   refuses most RTL8125 chips: you need a newer build.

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
