//! Step 4's partitions (`docs/riscv-computer.md`, "The steps"): three address spaces in three
//! scheduler domains, started by rust-sel4's capDL initializer from the description in
//! `tentzhen-system` (`step4`). Their threads all run this program; the role register says
//! which.
//!
//! - The console holds the serial port, and for each of its clients maps two pages: the
//!   client's, to read, and its own for that client, to read and write. It says it is up,
//!   through its own driver (`tentzhen-ns16550`), and then looks at each client's page in turn,
//!   for as long as it runs: a 9P request it finds there it answers in its own page
//!   (`tentzhen-console`, `tentzhen-ninep`). What a client writes to the file `cons` comes out
//!   of the serial port a line at a time, each line marked with that client's letter.
//! - The clients, b and c, hold no device. Each maps its own page, to read and write, and the
//!   console's page for it, to read. Both run one script: they ask the console the same
//!   things, in 9P, and say what they were answered, through `cons`. Then each spins.
//!
//! No partition has a capability in its CNode: a client reaches the console only by writing
//! its page, and learns its answer only by reading the console's. Neither waits in the kernel.
//! A partition looks at the other's page when its domain's turn comes.
//!
//! It is written for two platforms' serial ports: QEMU's `virt`, with its registers a byte
//! apart, and the board's, as seL4's Star64 platform has it, with its registers four bytes
//! apart. For any other platform there is no `Port`, and it doesn't compile.
//!
//! xtask reads what the console's port says, and holds it to the lines each client is to say
//! (`riscv-computer/xtask/src/exchange.rs`).
#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::sync::atomic::{AtomicUsize, Ordering};

use tentzhen_console::{Console, MSIZE, Out, Scratch, Views, WORDS};
use tentzhen_ninep::channel::Caller;
use tentzhen_ninep::page::Words;
use tentzhen_ns16550::Uart;
use tentzhen_partition_abi as abi;

sel4::sel4_cfg_if! {
    if #[sel4_cfg(PLAT_QEMU_RISCV_VIRT)] {
        type Port = tentzhen_ns16550::Mmio;
    } else if #[sel4_cfg(PLAT_STAR64)] {
        type Port = tentzhen_ns16550::Mmio32;
    }
}

// A channel's page is a page of memory.
const _: () = assert!(WORDS * 4 == 4096);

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

/// Where the serial port is mapped, for the panic handler: 0 in the clients, which have none.
static UART: AtomicUsize = AtomicUsize::new(0);

/// Room that is too much for a thread's stack: the console's, for one request and one reply,
/// and a client's, for a request and a reply.
struct Room<T>(UnsafeCell<T>);

// SAFETY: each partition has one thread, and each is its own copy of the program, so one
// thread alone reaches each of these.
unsafe impl<T> Sync for Room<T> {}

static SCRATCH: Room<Scratch> = Room(UnsafeCell::new(Scratch::NEW));
static FRAME: Room<[u8; MSIZE]> = Room(UnsafeCell::new([0; MSIZE]));
static REPLY: Room<[u8; MSIZE]> = Room(UnsafeCell::new([0; MSIZE]));

/// Takes a0 to a4, the registers the description sets, and reads each by the constant the
/// description sets it by.
extern "C" fn partition_main(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> ! {
    let args: [u64; abi::ARGS] = [a0, a1, a2, a3, a4];
    let (role, uart, page) = (
        args[abi::ARG_ROLE],
        args[abi::ARG_UART],
        args[abi::ARG_PAGE],
    );
    UART.store(uart as usize, Ordering::Relaxed);
    match role {
        abi::ROLE_CONSOLE if uart != 0 && page != 0 => console(uart, page, args[abi::ARG_VIEWS]),
        abi::ROLE_CLIENT if uart == 0 && page != 0 => client(page, args[abi::ARG_NAME]),
        _ => say(format_args!(
            "tentzhen-step4: unknown role, or not the pages its role has"
        )),
    }
    halt()
}

/// A channel's page, where a partition maps it: its [`WORDS`] words.
struct Page(*mut u32);

impl Page {
    /// The two pages of channel `channel` of a thread told its first channel's are at `first`:
    /// the client's page, and then the console's for it (`abi::channel_pages`).
    fn pair(first: u64, channel: usize) -> [Self; 2] {
        abi::channel_pages(first, channel as u64).map(|at| Self(at as *mut u32))
    }
}

impl Words for Page {
    fn size(&self) -> usize {
        WORDS
    }
    fn read(&self, index: usize) -> u32 {
        assert!(index < WORDS);
        // SAFETY: the description maps the page here, to be read, for the partition's life,
        // and the index is one of its words. The partition that writes the page may be
        // stopped part way through writing it, and doesn't run while this one does: the
        // kernels here run on one core, a domain at a time.
        unsafe { core::ptr::read_volatile(self.0.add(index)) }
    }
    fn write(&mut self, index: usize, value: u32) {
        assert!(index < WORDS);
        // SAFETY: as in `read`. A partition calls this only on the page of a channel that is
        // its own to write, which the description maps to be written; on the other the write
        // would fault, and stop the thread.
        unsafe { core::ptr::write_volatile(self.0.add(index), value) }
    }
}

/// The serial port, as the console's lines go out of it.
struct Serial(Uart<Port>);

impl Out for Serial {
    fn put(&mut self, byte: u8) {
        self.0.put(byte);
    }
}

/// The console: says it is up, and answers its clients, a look at each one's page after
/// another. What each one's channel shows is what `views` says, the word the description
/// sets: a word that says no views, and the console says so and serves nothing.
fn console(uart: u64, page: u64, views: u64) -> ! {
    // SAFETY: the description maps the serial port's registers here, in this partition alone, for
    // its life, and the partition has one thread.
    let mut out = Serial(Uart::new(unsafe { Port::new(uart as *mut u8) }));
    let Ok(views) = Views::<{ abi::CLIENTS }>::from_word(views) else {
        tentzhen_console::say(&mut out, "console: it was told no views");
        halt()
    };
    let Ok(mut console) = Console::of(&views) else {
        tentzhen_console::say(&mut out, "console: its views are no sessions");
        halt()
    };
    // SAFETY: this thread alone reaches it, and holds no other reference to it.
    let scratch = unsafe { &mut *SCRATCH.0.get() };
    tentzhen_console::say(&mut out, tentzhen_console::UP);
    loop {
        for client in 0..abi::CLIENTS {
            let [from, mut to] = Page::pair(page, client);
            console.poll(client, &from, &mut to, &mut out, scratch);
        }
        core::hint::spin_loop();
    }
}

/// A client: runs the script, through its page and the console's for it, and says for its
/// name the letter the description told it, `name`'s low byte.
fn client(page: u64, name: u64) -> ! {
    let wait = || {
        core::hint::spin_loop();
        true
    };
    // SAFETY: this thread alone reaches the two, and holds no other reference to either.
    let (frame, reply) = unsafe { (&mut *FRAME.0.get(), &mut *REPLY.0.get()) };
    let [own, console_s] = Page::pair(page, 0);
    let mut caller = Caller::new(own, console_s, wait, frame);
    let [name, ..] = name.to_le_bytes();
    if let Err(stopped) = tentzhen_console::client(&mut caller, reply, name) {
        say(format_args!(
            "tentzhen-step4: a client stopped: {stopped:?}"
        ));
    }
    halt()
}

/// A line through the kernel's console, on a kernel that prints.
#[sel4::sel4_cfg(PRINTING)]
fn say(line: core::fmt::Arguments) {
    let _ = writeln!(sel4::DebugWrite, "{line}");
}

/// On a kernel that doesn't print, nothing.
#[sel4::sel4_cfg(not(PRINTING))]
fn say(_: core::fmt::Arguments) {}

fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let uart = UART.load(Ordering::Relaxed);
    if uart != 0 {
        // SAFETY: as in `console`. A panic may interrupt a line the thread was printing.
        let mut out = Uart::new(unsafe { Port::new(uart as *mut u8) });
        let _ = writeln!(out, "tentzhen-step4: panic: {info}");
    } else {
        say(format_args!("tentzhen-step4: panic"));
    }
    halt()
}
