# Project #7: a RISC-V computer on Redox

Research date for everything below: 2026-12-02, unless a line says otherwise.

A RISC-V computer running Redox, an operating system written in Rust. The first is the StarFive
VisionFive 2 bought on 2026-11-30, and a more secure one is later to be the fab's computers. Jon,
2026-12-02: "Let's move the visionfive 2 to its own project. It's the only risc-v pc that was in
stock. we can get redox running on it fully, then when that works, and a more secure risc-v
computer is in stock, we can upgrade and then integrate it into the fab so the fab can use those
as its computers." The plan started from a draft Jon wrote with Claude the same day ("Where this
came from", below). Nothing has run on the board yet, and what each step would do is `unknown`
until it earns a grade. What already exists is in `prior-art.md`, "Redox on a RISC-V board".

## The steps

| step | passes when | needs bought |
|---|---|---|
| 1: Redox in QEMU on the lab computer, from its published image, then built from source | a test boots it and reads its login prompt on the serial console | nothing |
| 2: Redox on the VisionFive 2, to a login over its debug UART | a measurement record holds the console's log | the board is ordered; the Raspberry Pi Debug Probe's "U" port is a UART (`builds/debug-probe/v2.toml`); a power supply and a microSD card, `unknown` whether on hand |
| 3: every device on the board ("Running it fully") | each row of that table works under Redox on the board, shown by a test or a measurement record | `unknown` until each row is planned |
| 4: CortenForge on Redox on the board | `cortenforge-sim-thermostat` 0.9.0's Gibbs sampler, built for Redox, gives a histogram that matches its own `exact_distribution` within the distance and sample count `pbits.md`'s step 1 sets | nothing |
| 5: the upgrade, then the fab | a more secure RISC-V computer, in stock, runs what steps 1 to 4 ran ("The upgrade") | that computer |

**Step 1 was tried once by hand,** on 2026-12-02, and is not yet a test. Redox's server image for
RISC-V of 2026-11-19 (`redox_server_riscv64gc_2026-11-19_589_livedisk.iso.zst`, sha256
`f267e5de5f4c719f7c2d55a0fe6f26a2c9d02263d902cc4692d9726606ce9510`, as Redox's `SHA256SUM` lists
it) printed `redox login:` within 16 s of QEMU 11.1.3's start on the lab computer, a Mac (the log
was checked every 5 s). The command is Redox's own for macOS (book, `src/running-vm.md`, "RISC-V
image"), with the server image in place of the demo, and with no network, USB controller, display
or debug logging, the disk opened as a snapshot, and the console written to a file:

    qemu-system-riscv64 -smp 4 -m 2048 -serial file:serial.log -monitor none -display none \
      -drive if=pflash,format=raw,unit=0,file=/opt/homebrew/share/qemu/edk2-riscv-code.fd,readonly=on \
      -drive if=pflash,format=raw,unit=1,file=uefi-vars.fd \
      -machine virt,acpi=off -cpu max -vga none -audio none -nic none \
      -drive file=redox_server_riscv64gc_2026-11-19_589_livedisk.iso,format=raw,snapshot=on

On the way, Redox's virtio block driver stopped with an "UNHANDLED EXCEPTION", and the login came
anyway.

**Before step 2:** CLAUDE.md asks for explicit approval before flashing firmware to a device "not
listed as a lab target" (`lab/targets.toml`). Whether starting the board from an SD card counts is
Jon's to rule on, and the board goes into `lab/targets.toml` if it does. Step 2 is to write
nothing to the board's flash.

**For step 4:** Rust lists `riscv64gc-unknown-redox` at tier 3 (rust-lang/rust at 701bd4f5,
`src/doc/rustc/src/platform-support/redox.md`). Whether CortenForge's crates build for it is
`unknown` until tried.

## The board

The VisionFive 2 carries StarFive's JH-7110. Linux's device tree for it
(`arch/riscv/boot/dts/starfive/jh7110.dtsi`, torvalds/linux at 0df89587) gives four U74 cores,
each `rv64imafdc_zba_zbb` with an MMU of type `riscv,sv39`. It also gives one S7 core, `cpu@0`,
which is `rv64imac_zba_zbb`, has no MMU type and is marked `disabled`. Which variant of the board
arrived, by memory and revision, is read off it on arrival.

## How Redox starts on it

- **Through UEFI.** "Redox supports UEFI booting on x86-64, ARM64, and RISC-V 64-bit machines"
  (book, `src/boot-process.md`, redox-os/book at 4741931d). Its bootloader takes the device tree
  from UEFI's configuration table (`src/os/uefi/dtb.rs`), and the boot hart from
  RISCV_EFI_BOOT_PROTOCOL (`src/os/uefi/arch/riscv64/boot_protocol.rs`; redox-os/bootloader at
  f3d9261b). U-Boot offers that protocol on RISC-V by default (`EFI_RISCV_BOOT_PROTOCOL`,
  `default y`, in `lib/efi_loader/Kconfig`, u-boot/u-boot at 55e5c6c3). Whether the U-Boot in the
  board's flash, as sold, starts Redox's bootloader is `unknown` until tried.
- **With no driver for the SD card, at first.** "The current ISO image uses a bootloader to load the
  filesystem into memory (*livedisk*) and emulates a hard drive" (book, `src/real-hardware.md`). In
  step 1's run the login came after the block driver stopped. Whether the bootloader can read the
  image from the board's SD card through U-Boot is `unknown` until tried.
- **Its console.** Redox's kernel drives a UART that is `snps,dw-apb-uart` as a 16550, with 32-bit
  registers four bytes apart (`src/dtb/serial.rs` and `src/devices/uart_16550.rs`,
  redox-os/kernel at 8d5f7753). The JH-7110's UARTs are `snps,dw-apb-uart` with `reg-shift =
  <2>` and `reg-io-width = <4>`, the same spacing. Whether it prints on the board is `unknown`.
- **Its interrupts.** Redox's kernel takes a PLIC that is `sifive,plic-1.0.0`
  (`src/arch/riscv64/device/irqchip/mod.rs`), and the JH-7110's PLIC lists that.
- **Its memory map.** Redox moved to Sv39 on RISC-V "to make redox bootable on real hardware. Very
  few existing riscv devices support the Sv48 virtual addressing scheme" (redox-os/bootloader
  merge request 51, merged 2026-04-18). Sv39 is the U74's, above.

## Running it fully

Jon's "fully", as a proposal: every device that Linux's device tree for the board sets `okay`
(`jh7110-common.dtsi` and `jh7110-starfive-visionfive-2.dtsi`, at 0df89587) works under Redox.
What Redox has, as read in redox-os/base at 3f3e9c80 (`drivers/`) and the kernel at 8d5f7753:

| device | device tree | in Redox | a start |
|---|---|---|---|
| the console's UART | `snps,dw-apb-uart` | in the kernel, above | — |
| the SD card and the eMMC | `starfive,jh7110-mmc` | no driver; its one SD driver is `bcm2835-sdhcid`, for the Raspberry Pi's | `starfive-jh7110-dwmmc`, a "StarFive JH7110 DWMMC host wrapper for sdmmc-protocol", from rcore-os/tgoskits, and the crates it uses (`dwmmc-host`, `sdmmc-host`, `sdmmc-protocol`, `dma-api`), each Apache-2.0 on crates.io |
| two Ethernet ports | `starfive,jh7110-dwmac`, `snps,dwmac-5.20` | no driver; it has `e1000d`, `ixgbed`, `rtl8139d`, `rtl8168d` and `virtio-netd` | dwmac-rs (MIT), "dwmac ethernet driver in Rust on board `StarFive VisionFive 2`" |
| two PCIe ports | `starfive,jh7110-pcie` | `pcid` lists devices; nothing sets up this chip's PCIe | none found |
| an NVMe drive in the board's M.2 slot (which PCIe port the slot is on wasn't read) | — | `nvmed` | — |
| USB | `usb0`, as a USB device (`dr_mode = "peripheral"`) | `xhcid`, for a host; which of the board's USB ports sit behind PCIe wasn't read | — |
| I²C, SPI, PWM, and audio by PWM | `i2c0`, `i2c2`, `i2c5`, `i2c6`, `spi0`, `pwm0`, `pwm1`, `pwmdac` | not looked at | — |
| the boot flash | `qspi` | not looked at; step 2 writes nothing to it | — |
| the TPM board ("Its TPM board") | — | no TPM driver: a search for "tpm" in the kernel and in base found none (its one hit is a USB register's name, in `xhcid`) | — |

On Linux, this chip's clocks, resets and pins have drivers of their own (the device tree's
`syscrg` and `sysgpio` nodes). Under Redox, which of them U-Boot leaves set for each device is
`unknown`. HDMI and the camera's receiver aren't set `okay` in those two files, and weren't looked
at.

A driver written here goes to Redox, under its MIT licence (`LICENSE` in redox-os/kernel, base and
bootloader). Code under the GPL can't go in. weathered-steel's `jh71xx-pac`, `jh71xx-hal` and
`rustsbi-jh7110` are "GPL-3.0-only" (crates.io), and Linux's drivers are GPL. Whether Redox takes
code under Apache-2.0 wasn't asked.

## Its TPM board

ST's STPM4RasPIV21 board, ordering code SC-KTPM-RASPIKJ1, with an ST33KTPM2X (ST's data briefs
DB5185 Rev 3 and DB5174 Rev 3), which Jon said on 2026-11-30 he would order ("i will order the
TPM board now"), for the fab's checks on this board (`fab-security.md`, "Toward firmware with no
binary after the boot ROM"). It came here with the board. Its checks on arrival stand:

- The VisionFive 2's header has its SPI on pins 19, 21 and 23, with chip select 0 on pin 24, and pin
  26 is GPIO56 (StarFive's 40-pin header user guide, version 1.3). The boards Raspberry Pi's
  `tpm-slb9670` overlay names, "Iridium SLB9670" by Infineon and "LetsTrust TPM" by pi3g, select on
  chip select 1, pin 26: the overlay puts the TPM at `reg = <1>`, marked CE1 (raspberrypi/linux,
  rpi-6.12.y at 8f5f2e15). ST's board "is configured by default to CS0", and takes SPI or I²C.
- U-Boot's driver for the header's SPI controller, the PL022, "depends on ARM"
  (`drivers/spi/Kconfig`), so U-Boot can't reach a SPI TPM on this board without a change. Its I²C
  TPM driver depends on "TPM_V2 && DM_I2C", and the board's U-Boot already enables DM_I2C
  (`configs/starfive_visionfive2_defconfig`; both at u-boot/u-boot 55e5c6c3). Which bus works for
  U-Boot and Linux both is `unknown`.
- The ST33KTPM2X is "provided with four endorsement keys (EK) and EK certificates (RSA2048, RSA3072,
  ECC NIST P-256 and ECC NIST P-384)", for enrollment's check against its maker's certificate
  (`fab-security.md`, "Enrolling a computer").
- It is to be wired with jumper wires, so its reset and physical-presence pins reach no pin the
  board's software drives: U-Boot's SPI TPM driver warns that a "TPM gpio reset should not be used
  on secure production devices" (`drivers/tpm/tpm2_tis_spi.c`, at 55e5c6c3). Its reset "Must not be
  unconnected. External pull-up resistor required if it cannot be driven"; whether ST's board
  pulls it up is checked when it arrives.
- ST's board has a "TPM reset button to reset the TPM device without platform restart", soldered on
  by default, which "only restarts the TPM device and performs the TPM_Init" (DB5185). So a person
  at the board can restart its TPM while the board's software keeps running. The fab's verifier
  shows a changed reset count red even when every PCR is as it was
  (`a_restart_is_red_even_with_every_pcr_as_it_was`). Whether this TPM's reset count changes when
  the button is pressed is `unknown` until tried on the board. So is whether a reboot of the board
  restarts the TPM at all, with its reset on no pin the board drives.
- What measures the first stage is `unknown`: neither U-Boot doc read for `fab-security.md` says its
  chip's boot ROM measures anything.

## The upgrade

Jon's words, above: "when that works, and a more secure risc-v computer is in stock, we can
upgrade". What "more secure" is to mean is a proposal, from what this board lacks:

- **Firmware from source after its boot ROM** (`fab-security.md`, "Toward firmware with no binary
  after the boot ROM").
- **A hardware root that checks its firmware.** Without one, "firmware rewritten in its flash while
  the computer is off can report the old measurements" (`fab-security.md`, "Trust only the device
  in your pocket").
- **An IOMMU,** so a device on PCIe can't read all of memory. Linux's device tree for the JH-7110
  names none: a search for "iommu" in `jh7110.dtsi` finds nothing.
- **A TPM that its firmware and Redox both reach,** for the fab's verifier.

Whether the fab's computers would then run Redox, and so what would stand in for Fedora's image,
IMA and Keylime in `fab-security.md`, is Jon's to decide, and isn't decided here.

## Working with Redox's people

Each driver goes upstream to Redox first ("Build with what exists, and make friends", `vision.md`).
Talking with Redox's team is Jon's step. Jon's plan also reads Plan 9's papers, "Plan 9 from Bell
Labs" and "The Use of Name Spaces in Plan 9", and brings what they teach to Redox's community.
Redox has its own open question on starting with fewer layers: "On riscv, we could target SBI
directly and skip UEFI" (redox-os/bootloader issue 19, opened 2026-10-08).

## Where this came from

Jon's "Trusted RISC-V Workstation Spec (VisionFive 2 + Hailo-8)", drafted with Claude on
2026-12-02. Kept: Redox first, in QEMU and then on the board; drivers upstream; CortenForge on
Redox as a milestone; reading Plan 9; an upgrade later. Two of its open questions are answered
above, as read in Redox's code: "How does Redox boot on RISC-V, and does it use UEFI?" and "What
JH7110 or VisionFive 2 support does Redox have today?". Changed here:

- **One board, running Redox,** in place of the draft's two (one on Fedora, one on Redox): Jon's
  message, above.
- **Left out:** the Hailo-8 and keeping it from memory; Fedora and Ubuntu as daily systems; the
  desktop, the browser and the portable kit; Colorlight i9s as a root of trust and as a network
  tap; the p-bit tiles across several i9s, a candidate for `pbits.md`; the security scores against
  SpacemiT's K3, which have no source; 9front; and bootstrapping Rust with mrustc. Whether the K3,
  which the draft names as the upgrade, is in stock or meets "The upgrade" wasn't checked.

## What was searched

On 2026-12-02, my own reads. Redox's GitLab, through its API: the kernel (8d5f7753), bootloader
(f3d9261b), base (3f3e9c80), build system (55015988) and book (4741931d), downloaded and searched;
the first four's issues and merge requests, searched for "visionfive", "jh7110", "starfive" and
"riscv"; and its monthly news from November 2025 to October 2026. Linux's JH-7110 and VisionFive 2
device trees (0df89587). U-Boot's EFI options (55e5c6c3). crates.io, searched for "visionfive2",
"jh7110", "visionfive" and "starfive", and the licences it lists. GitHub, through its API:
rcore-os/tgoskits's tree (7a4841d8), dwmac-rs's README (e918894a), and seL4's list of platforms and
its Star64 files (3338f802). Rust's platform list (701bd4f5). Two web searches, for Redox on the
VisionFive 2 and on real RISC-V boards in 2026. Not seen: Redox's chat; the code search Redox's
GitLab keeps behind a login; the U-Boot in the board's flash as sold; and sources not in English.
What it can show is what these found, not that Redox has never run on this board.
