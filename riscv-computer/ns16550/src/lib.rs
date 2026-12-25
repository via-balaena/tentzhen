//! A polled output driver for the 16550 UART, the serial port of QEMU's `virt` machine: its device
//! tree lists `serial@10000000`, `compatible = "ns16550a"`, `reg = <0x00 0x10000000 0x00 0x100>`
//! and no `reg-shift`, so the registers are one byte apart (dumped from QEMU 11.1.3, 2026-12-02).
//! Output only: step 0's partition prints and reads nothing (`docs/riscv-computer.md`, "The
//! steps").
//!
//! The registers and the bit used are QEMU's model of the chip, `hw/char/serial.c` at v11.1.3
//! (qemu/qemu 34105b22, read 2026-12-02): it takes only byte-wide accesses (`assert(size == 1 &&
//! addr < 8)`), register 0 written is the byte to send unless the divisor latch is selected, and
//! register 5 read is the line status, whose `UART_LSR_THRE` (0x20) is set while the chip can take
//! another byte. The driver never selects the divisor latch, and leaves the line's speed and
//! format as the firmware before it set them.
//!
//! The VisionFive 2's port is a relative of that chip: seL4's device tree for the Star64, which has
//! the same chip on it, lists `serial@10000000`, `compatible = "snps,dw-apb-uart"`, `reg-shift = <2>`
//! and `reg-io-width = <4>`, so its registers are four bytes apart, and 32 bits are read and written
//! at a time (`tools/dts/star64.dts`, seL4 at 3338f802). StarFive's U-Boot takes the same from its
//! own tree, and drives the port with the code it drives a 16550 with, waiting for `UART_LSR_THRE`
//! before each byte (`arch/riscv/dts/jh7110.dtsi` and `ns16550_serial_putc`,
//! `drivers/serial/ns16550.c`, starfive-tech/u-boot at c4c67bb6, read 2026-12-25).
//!
//! The chip is reached through [`Registers`], so the driver's logic is tested on the host against a
//! model of it (the tests below) and runs on seL4 against the mapped device: [`Mmio`] on QEMU,
//! [`Mmio32`] on the board. That it prints on QEMU is `tested` by xtask's
//! `step0_boots_and_the_fp_probe_is_stopped`; that it prints on the board is `measured`
//! (`lab/records/2026-12-25-vf2-step0-boots.toml`).
#![cfg_attr(not(test), no_std)]

use core::fmt;

/// A 16550 has eight registers, at offsets 0 to 7.
pub const REGISTERS: usize = 8;
/// The transmit holding register, written: the byte to send.
pub const THR: usize = 0;
/// The line status register, read.
pub const LSR: usize = 5;
/// In [`LSR`]: the transmit holding register is empty, so the chip takes another byte.
pub const LSR_THRE: u8 = 0x20;
/// The scratch register, read and written: it keeps the last byte written to it, from 0 at reset,
/// and the chip does nothing else with it (`s->scr` in `serial.c`). The driver doesn't use it;
/// step 1's partitions do, to leave a mark in the port and look for it (`tentzhen-step1`).
pub const SCR: usize = 7;

/// A 16550's registers, by offset.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u8;
    fn write(&mut self, offset: usize, value: u8);
}

/// The registers, mapped into the partition's address space one byte apart.
pub struct Mmio {
    base: *mut u8,
}

impl Mmio {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to a 16550's registers, one byte apart, for as long as this
    /// lives.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base }
    }

    /// How many bytes past the first the register at `offset` is.
    pub const fn at(offset: usize) -> usize {
        offset
    }
}

impl Registers for Mmio {
    fn read(&mut self, offset: usize) -> u8 {
        assert!(offset < REGISTERS, "no register at {offset}");
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of them.
        unsafe { core::ptr::read_volatile(self.base.add(offset)) }
    }

    fn write(&mut self, offset: usize, value: u8) {
        assert!(offset < REGISTERS, "no register at {offset}");
        // SAFETY: as in `read`.
        unsafe { core::ptr::write_volatile(self.base.add(offset), value) }
    }
}

/// The registers, mapped into the partition's address space four bytes apart, each read and written
/// as 32 bits, of which a register is the low eight.
pub struct Mmio32 {
    base: *mut u32,
}

impl Mmio32 {
    /// # Safety
    ///
    /// `base` is mapped, uncached, to a 16550's registers, four bytes apart, for as long as this
    /// lives, and is a multiple of 4.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self { base: base.cast() }
    }

    /// How many bytes past the first the register at `offset` is.
    pub const fn at(offset: usize) -> usize {
        offset * size_of::<u32>()
    }
}

impl Registers for Mmio32 {
    fn read(&mut self, offset: usize) -> u8 {
        assert!(offset < REGISTERS, "no register at {offset}");
        // SAFETY: `new`'s caller mapped the registers, and the offset is one of them.
        unsafe { core::ptr::read_volatile(self.base.add(offset)) as u8 }
    }

    fn write(&mut self, offset: usize, value: u8) {
        assert!(offset < REGISTERS, "no register at {offset}");
        // SAFETY: as in `read`.
        unsafe { core::ptr::write_volatile(self.base.add(offset), value.into()) }
    }
}

/// The UART, for output.
pub struct Uart<R> {
    regs: R,
}

impl<R: Registers> Uart<R> {
    pub fn new(regs: R) -> Self {
        Self { regs }
    }

    /// Sends one byte, once the chip can take it.
    pub fn put(&mut self, byte: u8) {
        while self.regs.read(LSR) & LSR_THRE == 0 {}
        self.regs.write(THR, byte);
    }
}

/// Text, with each `\n` sent as `\r\n`.
impl<R: Registers> fmt::Write for Uart<R> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for byte in s.bytes() {
            if byte == b'\n' {
                self.put(b'\r');
            }
            self.put(byte);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::fmt::Write;

    /// A 16550 that reads busy for `busy_after_each` status reads after each byte it takes (and
    /// before the first), and refuses a byte written while it is busy.
    struct Model {
        busy: usize,
        busy_after_each: usize,
        status_reads: usize,
        sent: Vec<u8>,
    }

    impl Model {
        fn new(busy_after_each: usize) -> Self {
            Self {
                busy: busy_after_each,
                busy_after_each,
                status_reads: 0,
                sent: Vec::new(),
            }
        }
    }

    impl Registers for Model {
        fn read(&mut self, offset: usize) -> u8 {
            assert_eq!(offset, LSR, "only the line status is read");
            self.status_reads += 1;
            if self.busy > 0 {
                self.busy -= 1;
                0
            } else {
                LSR_THRE
            }
        }

        fn write(&mut self, offset: usize, value: u8) {
            assert_eq!(offset, THR, "only the transmit register is written");
            assert_eq!(self.busy, 0, "a byte was written while the chip was busy");
            self.sent.push(value);
            self.busy = self.busy_after_each;
        }
    }

    #[test]
    fn a_byte_waits_until_the_chip_can_take_it() {
        let mut uart = Uart::new(Model::new(3));
        uart.put(b'x');
        assert_eq!(uart.regs.sent, b"x");
        assert_eq!(
            uart.regs.status_reads, 4,
            "three busy reads, then the one that let it go"
        );
    }

    #[test]
    fn bytes_go_out_in_order_each_after_its_wait() {
        let mut uart = Uart::new(Model::new(2));
        write!(uart, "seL4").unwrap();
        assert_eq!(uart.regs.sent, b"seL4");
        assert_eq!(uart.regs.status_reads, 4 * 3);
    }

    #[test]
    #[should_panic(expected = "no register at 8")]
    fn the_mapped_registers_refuse_an_offset_past_the_eighth() {
        let mut registers = [0u8; REGISTERS];
        // SAFETY: eight bytes, for as long as the test runs.
        let mut mmio = unsafe { Mmio::new(registers.as_mut_ptr()) };
        mmio.write(THR, b'x');
        assert_eq!(mmio.read(THR), b'x');
        mmio.read(REGISTERS);
    }

    /// Each register is the low byte of its own 32-bit word, a write clears the word's other bits,
    /// and no write reaches another word.
    #[test]
    fn the_board_s_registers_are_the_low_bytes_of_eight_words() {
        let mut words: [u32; REGISTERS] = core::array::from_fn(|i| 0xffff_ff00 | (0x10 + i as u32));
        // SAFETY: eight words, for as long as the test runs.
        let mut mmio = unsafe { Mmio32::new(words.as_mut_ptr().cast()) };
        for i in 0..REGISTERS {
            assert_eq!(mmio.read(i), 0x10 + i as u8);
        }
        mmio.write(SCR, 0xa5);
        mmio.write(THR, b'x');
        assert_eq!((mmio.read(THR), mmio.read(SCR)), (b'x', 0xa5));
        assert_eq!(words[THR], u32::from(b'x'));
        assert_eq!(words[SCR], 0xa5);
        for (i, word) in words.iter().enumerate().take(SCR).skip(1) {
            assert_eq!(*word, 0xffff_ff00 | (0x10 + i as u32));
        }
    }

    #[test]
    #[should_panic(expected = "no register at 8")]
    fn the_board_s_registers_refuse_an_offset_past_the_eighth() {
        // One word more than the registers, so a read the assertion let through would be in bounds.
        let mut words = [0u32; REGISTERS + 1];
        // SAFETY: eight words and one more, for as long as the test runs.
        let mut mmio = unsafe { Mmio32::new(words.as_mut_ptr().cast()) };
        mmio.read(REGISTERS);
    }

    #[test]
    fn a_newline_goes_out_as_cr_lf() {
        let mut uart = Uart::new(Model::new(0));
        writeln!(uart, "a").unwrap();
        write!(uart, "b\n\nc").unwrap();
        assert_eq!(uart.regs.sent, b"a\r\nb\r\n\r\nc");
    }
}
