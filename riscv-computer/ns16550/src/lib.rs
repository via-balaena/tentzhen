//! A polled driver for the 16550 UART, the serial port of QEMU's `virt` machine: its device tree
//! lists `serial@10000000`, `compatible = "ns16550a"`, `reg = <0x00 0x10000000 0x00 0x100>` and no
//! `reg-shift`, so the registers are one byte apart (dumped from QEMU 11.1.3, 2026-12-02). It
//! sends, and it takes what has come in a byte at a time; it uses no interrupt.
//!
//! The registers and the bits used are QEMU's model of the chip, `hw/char/serial.c` at v11.1.3
//! (qemu/qemu 34105b22, read 2026-12-02 and 2026-12-25): it takes only byte-wide accesses
//! (`assert(size == 1 && addr < 8)`), register 0 written is the byte to send and read is the next
//! byte received, unless the divisor latch is selected, and register 5 read is the line status.
//! There `UART_LSR_THRE` (0x20) is set while the chip can take another byte to send,
//! `UART_LSR_DR` (0x01) while a received byte waits, and `UART_LSR_OE` (0x02) once a byte has come
//! in with nowhere to go; reading the status clears that one and the break bit. The driver never
//! selects the divisor latch, and leaves the line's speed and format, and whether the chip queues
//! what it receives, as the firmware before it set them.
//!
//! How many received bytes wait between two calls is the chip's business. QEMU's keeps 16 with its
//! queue on and one with it off (`UART_FIFO_LENGTH`, `serial_receive1`), and takes no more from
//! what feeds it than it has room for (`serial_can_receive`), so there a slow reader loses nothing.
//! The board's second port keeps 16 too, each way (`measured`:
//! `lab/records/2026-12-31-vf2-second-serial-port.toml`), and how many its first keeps is
//! `unknown`. A real line doesn't wait. [`Uart::lets_send`] asks the other end to, by a wire of its
//! own.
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
/// In [`LSR`]: the transmit holding register is empty, so the chip takes another byte. With its
/// queues on, the queue of bytes to send is empty, so it takes [`QUEUE`].
pub const LSR_THRE: u8 = 0x20;
/// How many bytes each of its queues holds, once they are on.
pub const QUEUE: usize = 16;
/// The queues' control register, written.
pub const FCR: usize = 2;
/// In [`FCR`]: the queues are on.
pub const FCR_ON: u8 = 0x01;
/// The modem control register, read and written.
pub const MCR: usize = 4;
/// In [`MCR`]: request to send, by which the port says to the other end that it may send.
pub const MCR_RTS: u8 = 0x02;
/// The receive buffer register, read: the next byte received.
pub const RBR: usize = 0;
/// In [`LSR`]: a received byte waits in [`RBR`].
pub const LSR_DR: u8 = 0x01;
/// In [`LSR`]: a byte came in with nowhere to go and is lost (overrun), a byte's parity was wrong,
/// a byte had no stop bit (framing), or the line was held low (break). QEMU's model sets the
/// first and the last; the middle two are the chip's (`UART_LSR_PE`, `UART_LSR_FE`).
pub const LSR_BROKEN: u8 = 0x1e;
/// The scratch register, read and written: it keeps the last byte written to it, from 0 at reset,
/// and the chip does nothing else with it (`s->scr` in `serial.c`). Step 1's partitions leave a
/// mark in the port by it and look for it (`tentzhen-step1`), and to the brain's guard whoever set
/// its port up leaves a byte in it ([`Uart::left`]).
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

/// What was received can't be trusted whole: the status bits of [`LSR_BROKEN`] that were set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken(pub u8);

/// The UART.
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

    /// Turns the chip's queues on. If they were off, what was in them may be lost.
    pub fn queues(&mut self) {
        self.regs.write(FCR, FCR_ON);
    }

    /// Gives the chip the first of `bytes`, as many as its queue holds, if the queue is empty, and
    /// says how many that is. It waits for nothing. The queues have to be on: without them the chip
    /// takes one byte and loses the rest.
    pub fn fill(&mut self, bytes: &[u8]) -> usize {
        if self.regs.read(LSR) & LSR_THRE == 0 {
            return 0;
        }
        let now = bytes.get(..QUEUE).unwrap_or(bytes);
        for byte in now {
            self.regs.write(THR, *byte);
        }
        now.len()
    }

    /// Tells the other end that it may send, or that it is to wait, by the wire of that name. An
    /// other end that doesn't look at the wire sends as it likes.
    pub fn lets_send(&mut self, may: bool) {
        let was = self.regs.read(MCR);
        let rts = if may { MCR_RTS } else { 0 };
        self.regs.write(MCR, was & !MCR_RTS | rts);
    }

    /// The byte that whoever set the port up left in it, at [`SCR`].
    pub fn left(&mut self) -> u8 {
        self.regs.read(SCR)
    }

    /// The next byte received, if one waits, without waiting for one. When the chip says a byte
    /// was lost or came in wrong, that is what is returned, and the byte waiting with the report
    /// is dropped: which byte a report is about depends on whether the chip queues, so no byte is
    /// passed on beside one. The status is read once, since reading it clears the report.
    pub fn get(&mut self) -> Result<Option<u8>, Broken> {
        let status = self.regs.read(LSR);
        let byte = (status & LSR_DR != 0).then(|| self.regs.read(RBR));
        match status & LSR_BROKEN {
            0 => Ok(byte),
            broken => Err(Broken(broken)),
        }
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

/// Up to `N` bytes that wait until the port takes them, so that whoever sends them doesn't.
pub struct Later<const N: usize> {
    bytes: [u8; N],
    /// Which of them are still to go.
    from: usize,
    to: usize,
}

impl<const N: usize> Later<N> {
    pub const fn new() -> Self {
        Self {
            bytes: [0; N],
            from: 0,
            to: 0,
        }
    }

    /// How many more it takes.
    pub fn room(&self) -> usize {
        N - self.to
    }

    /// Takes one, and says whether it had room for it.
    pub fn put(&mut self, byte: u8) -> bool {
        let Some(place) = self.bytes.get_mut(self.to) else {
            return false;
        };
        *place = byte;
        self.to += 1;
        true
    }

    /// Gives the port what it takes now ([`Uart::fill`]), and says whether any are left. It has
    /// room again once none is.
    pub fn go<R: Registers>(&mut self, port: &mut Uart<R>) -> bool {
        if self.from < self.to {
            self.from += port.fill(&self.bytes[self.from..self.to]);
        }
        if self.from == self.to {
            (self.from, self.to) = (0, 0);
        }
        self.from < self.to
    }
}

impl<const N: usize> Default for Later<N> {
    fn default() -> Self {
        Self::new()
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

    /// In [`LSR`]: a byte was lost, and the line was held low, as QEMU's model names them.
    const LSR_OE: u8 = 0x02;
    const LSR_BI: u8 = 0x10;
    /// How many received bytes QEMU's model queues (`UART_FIFO_LENGTH`).
    const QUEUED: usize = 16;

    /// The receiving side of QEMU's model, fed without its sender being held back: a byte arrives
    /// as in `serial_receive1`, and registers 0 and 5 are read as in `serial_ioport_read`.
    struct Receiver {
        queues: bool,
        waiting: std::collections::VecDeque<u8>,
        last: u8,
        status: u8,
        read: Vec<usize>,
    }

    impl Receiver {
        fn new(queues: bool) -> Self {
            Self {
                queues,
                waiting: Default::default(),
                last: 0,
                status: LSR_THRE,
                read: Vec::new(),
            }
        }

        fn arrives(&mut self, bytes: &[u8]) {
            for &byte in bytes {
                if self.queues {
                    if self.waiting.len() < QUEUED {
                        self.waiting.push_back(byte);
                    } else {
                        self.status |= LSR_OE;
                    }
                } else {
                    if self.status & LSR_DR != 0 {
                        self.status |= LSR_OE;
                    }
                    self.last = byte;
                }
                self.status |= LSR_DR;
            }
        }
    }

    impl Registers for Receiver {
        fn read(&mut self, offset: usize) -> u8 {
            self.read.push(offset);
            match offset {
                RBR if self.queues => {
                    let byte = self.waiting.pop_front().unwrap_or(0);
                    if self.waiting.is_empty() {
                        self.status &= !(LSR_DR | LSR_BI);
                    }
                    byte
                }
                RBR => {
                    self.status &= !(LSR_DR | LSR_BI);
                    self.last
                }
                LSR => {
                    let status = self.status;
                    self.status &= !(LSR_BI | LSR_OE);
                    status
                }
                _ => panic!("register {offset} is not read"),
            }
        }

        fn write(&mut self, offset: usize, _: u8) {
            panic!("register {offset} is written, and receiving writes nothing");
        }
    }

    #[test]
    fn with_nothing_received_the_status_is_read_and_no_byte() {
        for queues in [false, true] {
            let mut uart = Uart::new(Receiver::new(queues));
            assert_eq!(uart.get(), Ok(None));
            assert_eq!(uart.regs.read, [LSR]);
        }
    }

    #[test]
    fn received_bytes_come_in_their_order_each_after_one_look_at_the_status() {
        let mut uart = Uart::new(Receiver::new(true));
        uart.regs.arrives(b"seL4");
        let got: Vec<_> = (0..5).map(|_| uart.get()).collect();
        assert_eq!(
            got,
            [
                Ok(Some(b's')),
                Ok(Some(b'e')),
                Ok(Some(b'L')),
                Ok(Some(b'4')),
                Ok(None)
            ]
        );
        assert_eq!(
            uart.regs.read,
            [LSR, RBR, LSR, RBR, LSR, RBR, LSR, RBR, LSR]
        );

        let mut uart = Uart::new(Receiver::new(false));
        for byte in *b"seL4" {
            uart.regs.arrives(&[byte]);
            assert_eq!(uart.get(), Ok(Some(byte)));
        }
        assert_eq!(uart.get(), Ok(None));
    }

    /// With no queue the second byte overwrites the first; the report comes once, the byte
    /// waiting with it is dropped, and the port is clean after.
    #[test]
    fn a_byte_lost_with_no_queue_is_reported_once_and_no_byte_beside_it() {
        let mut uart = Uart::new(Receiver::new(false));
        uart.regs.arrives(b"ab");
        assert_eq!(uart.get(), Err(Broken(LSR_OE)));
        assert_eq!(uart.regs.read, [LSR, RBR]);
        assert_eq!(uart.get(), Ok(None));
        uart.regs.arrives(b"c");
        assert_eq!(uart.get(), Ok(Some(b'c')));
    }

    /// With the queue full the seventeenth byte is the one lost; the report costs the first, and
    /// the fifteen behind it still come.
    #[test]
    fn a_byte_lost_past_a_full_queue_is_reported_once_and_costs_the_one_waiting() {
        let sent: Vec<u8> = (b'a'..).take(QUEUED + 1).collect();
        let mut uart = Uart::new(Receiver::new(true));
        uart.regs.arrives(&sent);
        assert_eq!(uart.get(), Err(Broken(LSR_OE)));
        let rest: Vec<_> = (0..QUEUED).map(|_| uart.get()).collect();
        let mut kept: Vec<_> = sent[1..QUEUED].iter().map(|&b| Ok(Some(b))).collect();
        kept.push(Ok(None));
        assert_eq!(rest, kept);
    }

    /// A chip that reads one status, then one byte if asked.
    struct Fixed {
        status: u8,
        byte_read: bool,
    }

    impl Registers for Fixed {
        fn read(&mut self, offset: usize) -> u8 {
            match offset {
                LSR => self.status,
                RBR => {
                    assert!(!self.byte_read, "the byte is read once");
                    self.byte_read = true;
                    0xa5
                }
                _ => panic!("register {offset} is not read"),
            }
        }

        fn write(&mut self, offset: usize, _: u8) {
            panic!("register {offset} is written, and receiving writes nothing");
        }
    }

    /// Every status there is: a byte is read when one waits and only then; each of the four
    /// reports alone, and any of them together, is what comes back, and no other bit is one.
    #[test]
    fn each_status_gives_its_byte_or_its_report() {
        assert_eq!(LSR_BROKEN, 0x02 | 0x04 | 0x08 | 0x10);
        for status in 0..=u8::MAX {
            let mut uart = Uart::new(Fixed {
                status,
                byte_read: false,
            });
            let waits = status & 0x01 != 0;
            let expected = match status & 0x1e {
                0 => Ok(waits.then_some(0xa5)),
                reports => Err(Broken(reports)),
            };
            assert_eq!(uart.get(), expected, "status {status:#04x}");
            assert_eq!(uart.regs.byte_read, waits, "status {status:#04x}");
        }
    }

    /// The board's port gives a received byte as the low eight bits of its first word, when bit
    /// 0 of its sixth says one waits.
    #[test]
    fn the_board_s_port_is_read_through_its_words() {
        let mut words = [0u32; REGISTERS];
        words[0] = 0xffff_ff00 | u32::from(b'x');
        words[5] = 0xffff_ff01;
        // SAFETY: eight words, for as long as the test runs.
        let mut uart = Uart::new(unsafe { Mmio32::new(words.as_mut_ptr().cast()) });
        assert_eq!(uart.get(), Ok(Some(b'x')));
    }

    #[test]
    fn a_newline_goes_out_as_cr_lf() {
        let mut uart = Uart::new(Model::new(0));
        writeln!(uart, "a").unwrap();
        write!(uart, "b\n\nc").unwrap();
        assert_eq!(uart.regs.sent, b"a\r\nb\r\n\r\nc");
    }

    /// A 16550 with its queues on: it takes 16 bytes to send, says it has room once it has none,
    /// and keeps what is written to its modem control register.
    #[derive(Default)]
    struct Queued {
        going: Vec<u8>,
        modem: u8,
        queues: u8,
    }

    impl Registers for &mut Queued {
        fn read(&mut self, offset: usize) -> u8 {
            match offset {
                LSR if self.going.is_empty() => LSR_THRE,
                LSR => 0,
                MCR => self.modem,
                _ => panic!("read {offset}"),
            }
        }
        fn write(&mut self, offset: usize, value: u8) {
            match offset {
                THR => {
                    assert!(self.going.len() < QUEUE, "a byte with no room");
                    self.going.push(value);
                }
                MCR => self.modem = value,
                FCR => self.queues = value,
                _ => panic!("wrote {offset}"),
            }
        }
    }

    /// As many as the queue holds, in order, and none while any of the last ones is still in it.
    #[test]
    fn it_fills_the_queue_and_waits_for_nothing() {
        let bytes: Vec<u8> = (0..40).collect();
        let mut chip = Queued::default();
        let mut sent = 0;
        for more in [16, 16, 8, 0] {
            assert_eq!(Uart::new(&mut chip).fill(&bytes[sent..]), more);
            assert_eq!(chip.going, bytes[sent..sent + more]);
            sent += more;
            if more > 0 {
                assert_eq!(Uart::new(&mut chip).fill(&bytes[..1]), 0);
                chip.going.clear();
            }
        }
    }

    /// What was left in the port is read, and nothing is written.
    #[test]
    fn it_reads_the_byte_that_was_left_in_it() {
        struct Left;
        impl Registers for Left {
            fn read(&mut self, offset: usize) -> u8 {
                assert_eq!(offset, SCR);
                0xa5
            }
            fn write(&mut self, offset: usize, _: u8) {
                panic!("wrote {offset}");
            }
        }
        assert_eq!(Uart::new(Left).left(), 0xa5);
    }

    #[test]
    fn it_turns_the_queues_on() {
        let mut chip = Queued::default();
        Uart::new(&mut chip).queues();
        assert_eq!(chip.queues, 1);
    }

    /// What waits goes in order, each time as much as the port takes. While some of it is left no
    /// more than the room behind it is taken, and once it has gone there is room for all again.
    #[test]
    fn bytes_that_wait_go_in_order_as_the_port_takes_them() {
        let mut chip = Queued::default();
        let mut later = Later::<32>::new();
        assert!(!later.go(&mut Uart::new(&mut chip)));
        assert_eq!((later.room(), chip.going.len()), (32, 0));
        let bytes: Vec<u8> = (0..32).collect();
        assert!(bytes[..30].iter().all(|byte| later.put(*byte)));
        assert_eq!(later.room(), 2);

        assert!(later.go(&mut Uart::new(&mut chip)));
        assert_eq!(chip.going, bytes[..16]);
        // The port has no room, and takes nothing, however often it is asked.
        assert!(later.go(&mut Uart::new(&mut chip)));
        assert_eq!(chip.going, bytes[..16]);
        assert!(later.put(bytes[30]) && later.put(bytes[31]) && !later.put(99));
        assert_eq!(later.room(), 0);

        chip.going.clear();
        assert!(!later.go(&mut Uart::new(&mut chip)));
        assert_eq!((later.room(), &chip.going[..]), (32, &bytes[16..]));
    }

    /// The wire goes up and down, and the register's other bits stay as they were.
    #[test]
    fn it_lets_the_other_end_send_and_leaves_the_other_wires() {
        for other in [0, 0x01, 0x08, 0x1d] {
            let mut chip = Queued {
                modem: other,
                ..Queued::default()
            };
            for may in [true, true, false, false, true] {
                Uart::new(&mut chip).lets_send(may);
                assert_eq!(chip.modem, if may { other | MCR_RTS } else { other });
            }
        }
    }
}
