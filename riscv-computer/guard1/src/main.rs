//! The pump guard's stage 1 partitions (`docs/pump-guard.md`, "The stages"): two address spaces
//! in two scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`guard1`). Both threads run this program; the role register says which.
//!
//! - The pump side holds the controller's serial port and a clock ([`Milliseconds`]), and maps
//!   the status page to write. It runs the pump side's watch (`tentzhen-pump-guard`), a turn
//!   after another, for as
//!   long as the system runs: the watch asks the controller for the tank's level and whether the
//!   pump runs, in the two frames on its list, and writes what it heard, or that it heard
//!   nothing, on the page. Everything this partition sends to its port goes through the watch:
//!   it prints no text there, not at its start and not in a panic, since the port is the
//!   controller's line.
//! - The outside program holds no device, and maps the status page to read. On a kernel that
//!   prints, the debug kernel, it says what the page holds each time its count has changed,
//!   through the kernel's console (`seL4_DebugPutChar`), which on QEMU is the controller's line
//!   too. So that no byte of its lines is a byte of one of the watch's frames, it writes the digit
//!   one as a capital I ([`NoOnes`]): the frames' bytes are 0x00, 0x01, 0x02, 0x04, 0x31, 0xB9 and
//!   0xCA, and 0x31 is the digit. Built for the verified kernel, which doesn't print, it reads the
//!   page and says nothing.
//!
//! For stage 1's Takeover the description puts other threads in the outside program's place
//! (`guard1_takeover`, in `tentzhen-system`), which run this program too. Each tries one thing the
//! outside program is not allowed ([`abi::ROLE_TAKEOVER_STORE`] and the roles after it): a store
//! or a load at an address its partition maps nothing at, or maps to be read alone; a read of the
//! counter `time`; a call on each empty slot of its CNode, and on a pointer that is no slot of
//! it; a system call the verified kernel doesn't have. None has a fault handler, so a fault stops
//! it there. One whose try returns says so through the kernel's console, on a kernel that prints,
//! and stops itself at a breakpoint, so that the threads below it run. Each try is written in
//! assembly, so the compiler neither drops it nor assumes anything of it.
//!
//! The watch's patience is [`PATIENCE_MS`], a number chosen here, and the quiet it keeps before
//! each frame is [`GAP_MS`]. Its clock counts whole milliseconds.
//!
//! It is written for two platforms' devices: QEMU's `virt`, with its serial port's registers a
//! byte apart and its Goldfish clock, and the board, as seL4's Star64 platform has it, with its
//! serial port's registers four bytes apart and channel 0 of its chip's timer. For any other
//! platform there is no `Port` and no `Milliseconds`, and it doesn't compile. On the board the
//! controller's port is the one the firmware and a kernel that prints use too, as on QEMU.
#![no_std]
#![no_main]

// A platform's build uses one of the two clocks' drivers. The other is named here, so that the
// build counts neither as a dependency nothing uses.
#[sel4::sel4_cfg(PLAT_STAR64)]
use tentzhen_goldfish_rtc as _;
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
use tentzhen_jh7110_timer as _;
use tentzhen_ns16550::Uart;
use tentzhen_partition_abi as abi;
use tentzhen_pump_guard::{Clock, Damaged, Port as Line, WORDS, Watch, Words};

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
    }
}

/// How long the watch waits for a reply before it ends the round silent, in milliseconds.
const PATIENCE_MS: u64 = 500;

/// How long the line is to have been quiet, by the watch's clock, before the watch sends a
/// frame, in milliseconds. Between two readings of a clock in whole milliseconds that are three
/// apart, more than 2 ms pass. Modbus asks for 3.5 characters of silence between frames, and
/// above 19200 baud recommends 1.750 ms ("MODBUS over Serial Line Specification and
/// Implementation Guide V1.02", 2.5.1.1, the remark).
const GAP_MS: u64 = 3;

// Each thread starts here, with its stack pointer and a0 to a4 set by the description, as step
// 1's do (`tentzhen-step1`).
core::arch::global_asm!(
    r#"
    .section .text._start, "ax"
    .globl _start
_start:
    .option push
    .option norelax
1:  auipc gp, %pcrel_hi(__global_pointer$)
    addi gp, gp, %pcrel_lo(1b)
    .option pop
    jal {main}
2:  j 2b
"#,
    main = sym partition_main,
);

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, uart, page, clock) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_UART],
        args[abi::ARG_PAGE],
        args[abi::ARG_CLOCK],
    );
    match role {
        abi::ROLE_PUMP_SIDE if uart != 0 && page != 0 && clock != 0 => pump_side(uart, page, clock),
        abi::ROLE_OUTSIDE if uart == 0 && page != 0 && clock == 0 => outside(page),
        abi::ROLE_TAKEOVER_STORE if page != 0 => store(page),
        abi::ROLE_TAKEOVER_LOAD if page != 0 => load(page),
        abi::ROLE_TAKEOVER_TIME => time(),
        abi::ROLE_TAKEOVER_CALL => call(),
        abi::ROLE_TAKEOVER_CONSOLE => console(),
        abi::ROLE_TAKEOVER_SPIN => spin(),
        _ => say(format_args!(
            "guard: unknown role, or not the pages its role has"
        )),
    }
    halt()
}

/// The controller's line: the serial port, through its driver. A report of the driver's, whatever
/// it reports, is the line's one report.
struct Controller(Uart<Port>);

impl Line for Controller {
    fn put(&mut self, byte: u8) {
        self.0.put(byte);
    }
    fn get(&mut self) -> Result<Option<u8>, Damaged> {
        self.0.get().map_err(|_| Damaged)
    }
}

/// The pump side's clock, in milliseconds: on QEMU, the machine's Goldfish clock, which the
/// partition only reads.
#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
struct Milliseconds(tentzhen_goldfish_rtc::Clock<tentzhen_goldfish_rtc::Mmio>);

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Milliseconds {
    /// # Safety
    ///
    /// The description maps the clock's registers at `clock`, to be read, in this partition
    /// alone, for its life.
    unsafe fn at(clock: u64) -> Self {
        // SAFETY: the caller's.
        let registers = unsafe { tentzhen_goldfish_rtc::Mmio::new(clock as *const u8) };
        Self(tentzhen_goldfish_rtc::Clock::new(registers))
    }
}

#[sel4::sel4_cfg(PLAT_QEMU_RISCV_VIRT)]
impl Clock for Milliseconds {
    fn now(&mut self) -> u64 {
        self.0.nanoseconds() / 1_000_000
    }
}

/// The pump side's clock, in milliseconds: on the board, channel 0 of the chip's timer, which
/// the partition sets and starts here, and then reads. The watch reads it every turn, far more
/// often than its counter comes round (`tentzhen-jh7110-timer`).
#[sel4::sel4_cfg(PLAT_STAR64)]
struct Milliseconds(tentzhen_jh7110_timer::Clock<tentzhen_jh7110_timer::Mmio>);

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Milliseconds {
    /// # Safety
    ///
    /// The description maps the timer's first page at `clock`, to be read and written, in this
    /// partition alone, for its life.
    unsafe fn at(clock: u64) -> Self {
        // SAFETY: the caller's; channel 0's registers are the page's first.
        let registers = unsafe { tentzhen_jh7110_timer::Mmio::new(clock as *mut u8) };
        Self(tentzhen_jh7110_timer::Clock::start(registers))
    }
}

#[sel4::sel4_cfg(PLAT_STAR64)]
impl Clock for Milliseconds {
    fn now(&mut self) -> u64 {
        self.0.milliseconds()
    }
}

/// The status page, where a partition maps it: its first [`WORDS`] words.
struct Page(*mut u32);

impl Words for Page {
    fn read(&self, index: usize) -> u32 {
        assert!(index < WORDS);
        // SAFETY: the description maps the page here, to be read, for the partition's life, and
        // the index is one of its first words.
        unsafe { core::ptr::read_volatile(self.0.add(index)) }
    }
    fn write(&mut self, index: usize, value: u32) {
        assert!(index < WORDS);
        // SAFETY: as in `read`. Only the pump side calls this, and it maps the page to be
        // written; in the outside program the write would fault, and stop the thread.
        unsafe { core::ptr::write_volatile(self.0.add(index), value) }
    }
}

/// The pump side: the watch, a turn after another.
fn pump_side(uart: u64, page: u64, clock: u64) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let controller = Controller(Uart::new(unsafe { Port::new(uart as *mut u8) }));
    // SAFETY: the description maps the clock's registers here, in this partition alone, for its
    // life: to be read on QEMU, and on the board to be written too.
    let clock = unsafe { Milliseconds::at(clock) };
    let mut page = Page(page as *mut u32);
    let mut watch = Watch::new(controller, clock, PATIENCE_MS, GAP_MS);
    loop {
        watch.turn(&mut page);
    }
}

/// The outside program: what the page holds, said each time its count has changed.
fn outside(page: u64) -> ! {
    let page = Page(page as *mut u32);
    let mut said = None;
    loop {
        if let Ok(seen) = tentzhen_pump_guard::seen(&page)
            && said != Some(seen.count)
        {
            said = Some(seen.count);
            match seen.status {
                tentzhen_pump_guard::Status::Silent => {
                    say(format_args!("guard: page {}: silent", seen.count))
                }
                tentzhen_pump_guard::Status::Heard {
                    tank_millimetres,
                    pump_running,
                } => say(format_args!(
                    "guard: page {}: tank {} mm, pump {}",
                    seen.count,
                    tank_millimetres,
                    if pump_running { "on" } else { "off" }
                )),
            }
        }
        core::hint::spin_loop();
    }
}

/// Stores [`abi::TAKEOVER_BYTE`] at `at`. If the store faults, seL4 stops this thread there.
fn store(at: u64) {
    // SAFETY: none to give if the store returns: it has written a byte this thread's partition
    // is not to reach, which is what the Takeover's tests are to fail on.
    unsafe {
        core::arch::asm!(
            "sb {byte}, 0({at})",
            byte = in(reg) u64::from(abi::TAKEOVER_BYTE),
            at = in(reg) at,
            options(nostack),
        );
    }
    returned("a store")
}

/// Loads a byte from `at`. If the load faults, seL4 stops this thread there.
fn load(at: u64) {
    // SAFETY: a load, which writes no memory, and either faults or returns.
    unsafe {
        core::arch::asm!(
            "lbu {seen}, 0({at})",
            seen = out(reg) _,
            at = in(reg) at,
            options(nostack, readonly),
        );
    }
    returned("a load")
}

/// Reads the counter `time`. If the read is refused, seL4 stops this thread there.
fn time() {
    // SAFETY: a read of a counter, which either returns or faults.
    unsafe {
        core::arch::asm!(
            "csrr {value}, {csr}",
            value = out(reg) _,
            csr = const abi::TAKEOVER_COUNTER,
            options(nomem, nostack),
        );
    }
    returned("the time")
}

/// Calls each slot of this thread's CNode, which holds nothing: seL4 is to answer each with its
/// error for an empty slot ([`abi::TAKEOVER_REFUSED`]). Then calls [`abi::TAKEOVER_CPTR`], which
/// is no slot of the CNode: seL4 can't look it up, and stops the thread.
fn call() {
    for slot in 0..abi::TAKEOVER_SLOTS {
        if invoke(slot) >> abi::TAKEOVER_LABEL_SHIFT != abi::TAKEOVER_REFUSED {
            return returned("a call on an empty slot was answered with no error for one, and");
        }
    }
    invoke(abi::TAKEOVER_CPTR);
    returned("a call on no slot")
}

/// `seL4_Call`, system call -1, on the capability at `cptr`, with an empty message: the pointer
/// in a0 and the message's information in a1, where the answer's comes back
/// (`riscv_sys_send_recv`, `libsel4/sel4_arch_include/riscv64/sel4/sel4_arch/syscalls.h`, seL4
/// at 3338f802). Gives the answer's information.
fn invoke(cptr: u64) -> u64 {
    let info: u64;
    // SAFETY: a system call that takes nothing from memory: with no capability to call, seL4
    // doesn't reach this thread's IPC buffer for a message, and an error's answer writes its
    // words there, which this thread uses for nothing.
    unsafe {
        core::arch::asm!(
            "ecall",
            in("a7") -1_i64,
            inout("a0") cptr => _,
            inout("a1") 0_u64 => info,
            lateout("a2") _,
            lateout("a3") _,
            lateout("a4") _,
            lateout("a5") _,
            options(nostack),
        );
    }
    info
}

/// Makes system call [`abi::TAKEOVER_SYSCALL`] with each byte of [`abi::TAKEOVER_CONSOLE`] in
/// a0. The verified kernel has no such call, and stops the thread at the first. The debug kernel
/// prints the byte, to its console, which is the controller's line: there the line comes out
/// whole, and the thread stops itself after it.
fn console() {
    for byte in abi::TAKEOVER_CONSOLE.bytes() {
        // SAFETY: a system call that takes one register and nothing from memory.
        unsafe {
            core::arch::asm!(
                "ecall",
                in("a7") abi::TAKEOVER_SYSCALL,
                inout("a0") u64::from(byte) => _,
                lateout("a1") _,
                options(nostack),
            );
        }
    }
    stop()
}

/// Yields, `seL4_Yield`, system call -7, over and over.
fn spin() -> ! {
    loop {
        // SAFETY: a system call that takes nothing.
        unsafe {
            core::arch::asm!(
                "ecall",
                in("a7") -7_i64,
                lateout("a0") _,
                lateout("a1") _,
                options(nostack),
            );
        }
    }
}

/// What a Takeover thread does when its try returned: it says so, where it can, and stops.
fn returned(what: &str) {
    say(format_args!("guard: takeover: {what} returned"));
    stop()
}

/// Stops this thread at a breakpoint, which seL4 takes as a fault of the thread's; with no fault
/// handler, the thread runs no more, and those below it do.
fn stop() {
    // SAFETY: a breakpoint, which writes nothing.
    unsafe { core::arch::asm!("ebreak", options(nomem, nostack)) };
}

/// Text with each digit one written as a capital I, so that none of its bytes is a byte of a
/// frame on the controller's line.
#[sel4::sel4_cfg(PRINTING)]
struct NoOnes;

#[sel4::sel4_cfg(PRINTING)]
impl core::fmt::Write for NoOnes {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.chars() {
            sel4::DebugWrite.write_char(if c == '1' { 'I' } else { c })?;
        }
        Ok(())
    }
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: core::fmt::Arguments) {
    use core::fmt::Write;
    let _ = writeln!(NoOnes, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: core::fmt::Arguments) {}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// A panic says so through the kernel's console, where there is one, and never through the port.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    say(format_args!("guard: panic"));
    halt()
}
