//! The system's description, written as the spec rust-sel4's capDL initializer builds the system
//! from (`docs/riscv-computer.md`, "Built on seL4"). rust-sel4's own builds get that spec from
//! seL4's `parse-capDL`, in Haskell, or from a Python library; here it is written in Rust with
//! rust-sel4's own types for it (`sel4-capdl-initializer-types`), as JSON for
//! `sel4-capdl-initializer-add-spec`, which embeds it in the initializer.
//!
//! Step 0's system ([`step0`]) is one partition: one address space, mapped from the partition's
//! ELF image ([`Image`]), and two threads in it, the fault handler and the probe
//! (`tentzhen-step0`). Each thread has a stack with an unmapped page on either side, an IPC buffer,
//! and a CNode with one capability, to the one endpoint: the probe's can send with grant-reply,
//! which is what seL4 needs to deliver the probe's faults there; the handler's can only receive.
//! The serial port's page is the one device mapped, not executable, and marked uncached. On RISC-V
//! the mark changes nothing: the initializer gives seL4 the same attributes, 0, for cached and
//! uncached (`crates/sel4-capdl-initializer/types/src/when_sel4.rs`), and seL4 writes no cache bit
//! into a page's entry (`makeUserPTE`, `src/arch/riscv/kernel/vspace.c`, seL4 at 3338f802). Whether
//! the page is cached is up to the chip, not seL4, and on the board it is `unknown`. Both threads
//! run in one scheduler domain, [`STEP0_DOMAIN`], not the initializer's, and the domain schedule
//! runs that domain alone. Each rule is a test below.
//!
//! Step 1's system ([`step1`]) is two partitions, each built as step 0's is ([`partition`]), from
//! one image, in frames of its own: a, which maps the serial port, with one thread, whose IPC
//! buffer and stack's lowest page are at fixed physical addresses in RAM; and b, which maps no
//! device, with five, each told where one of a's pages is to try to read it ([`Probe`]); each
//! partition in a domain of its own, which the schedule runs in turn. Its rules are tests below
//! too.
//!
//! Step 3's system ([`step3`]) is three partitions from one image: a, the timekeeper, which maps
//! the serial port and a clock, and b and c, which each count in a page of its own that a maps to
//! read; each in a domain of its own, with a turn of its own length ([`STEP3_TICKS`]).
//!
//! The initializer takes the objects in the order listed (`create_objects`, in
//! `crates/sel4-capdl-initializer/src/initialize.rs`, rust-sel4 at f631577e): first those at a
//! fixed physical address, in address order, then the rest from the largest to the smallest. It
//! walks its untypeds in address order, filling each, with the largest of the rest that fit or with
//! placeholders, up to the next object at a fixed address, which it creates at the address it has
//! reached, without comparing the two; and it stops with a failed assertion if an object's size
//! isn't the one its place says. So the description is sorted that way, with seL4's sizes for each
//! object ([`Sizes`]).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::num::NonZero;

use object::LittleEndian;
use object::elf;
use object::read::elf::{ElfFile64, FileHeader, ProgramHeader};
pub use sel4_capdl_initializer_types::InputSpec;
use sel4_capdl_initializer_types::{
    Cap, CapSlot, CapTableEntry, DomainSchedDuration, DomainSchedEntry, Fill, FillEntry,
    FillEntryContent, FillEntryContentFileOffset, NamedObject, Object, ObjectId, Rights, Spec,
    Word, cap, object as obj,
};
use tentzhen_partition_abi as abi;

pub mod platform;
pub mod policy;

/// What a frame is filled with: bytes of a file in `add-spec`'s fill directory.
pub type Data = Fill<FillEntryContentFileOffset>;

pub const PAGE_BITS: u8 = 12;
pub const PAGE: u64 = 1 << PAGE_BITS;

/// The serial port: QEMU `virt`'s, `serial@10000000`, `reg = <0x00 0x10000000 0x00 0x100>` in its
/// device tree (QEMU 11.1.3, 2026-12-02), and the board's, `serial@10000000` in seL4's tree for the
/// Star64 (`tools/dts/star64.dts`, at 3338f802).
pub const UART_PADDR: u64 = 0x1000_0000;
/// The board's second serial port, UART1, which the brain's guard has for its line to a machine:
/// `serial@10010000`, `reg = <0x00 0x10010000 0x00 0x10000>`, in seL4's tree for the Star64
/// (`tools/dts/star64.dts`, at 3338f802), where it is `disabled`. It is off until something
/// switches it on, which the build tool has U-Boot do (`docs/machine-dock.md`, "The second serial
/// port").
pub const LINE_PADDR: u64 = 0x1001_0000;
/// Where QEMU's `virt` has its Goldfish clock (`rtc@101000`, in the device tree QEMU 11.1.3 gives
/// seL4's build): the pump guard's pump side's time there (`tentzhen-goldfish-rtc`).
pub const RTC_PADDR: u64 = 0x10_1000;
/// Where the board's chip has its timer (`timer@13050000`, `reg = <0x00 0x13050000 0x00 0x10000>`,
/// in seL4's tree for the Star64, `tools/dts/star64.dts`, at 3338f802), whose first page holds the
/// registers of its four channels, 0x40 bytes apart: the pump guard's pump side's time there, by
/// channel 0 (`tentzhen-jh7110-timer`).
pub const TIMER_PADDR: u64 = 0x1305_0000;
/// Where the board's chip has its watchdog (`wdog@13070000`, `reg = <0x00 0x13070000 0x00
/// 0x10000>`, in seL4's tree for the Star64, `tools/dts/star64.dts`, at 3338f802), whose first page
/// holds every register its driver reads or writes, its lock at 0xc00 among them
/// (`tentzhen-jh7110-watchdog`): for the brain's guard that feeds it ([`brain_watched`]).
pub const WATCHDOG_PADDR: u64 = 0x1307_0000;
/// Where the board's chip has the block that makes pulses by itself (`pwm@120d0000`, `reg = <0x00
/// 0x120d0000 0x00 0x10000>`, in the same tree), whose first page holds the four registers of its
/// first output that its driver writes (`tentzhen-jh7110-pulses`): for the brain's table part that
/// sets it ([`brain_pulsed`]).
pub const PULSES_PADDR: u64 = 0x120d_0000;

/// Where seL4 maps physical address 0, and from there all of physical memory, for itself: its
/// window onto memory, on 64-bit RISC-V with three levels of page table (`PPTR_BASE`, with
/// `PADDR_BASE` 0, in `include/arch/riscv/arch/64/mode/hardware.h`, seL4 at 3338f802), up to
/// `PPTR_TOP`, 254 GiB on. It maps the window in entries a user can't use (`pte_next`, whose user
/// bit is 0, in `map_kernel_window`, `src/arch/riscv/kernel/vspace.c`): a leaf for each gigabyte,
/// but the gigabyte its own image is in, whose entry points at the table of 2 MiB leaves
/// [`KERNEL_IMAGE_WINDOW`] maps it through (`map_kernel_window`, and the comment that opens
/// `hardware.h`). It copies those entries into every address space's top table
/// (`copyGlobalMappings`), so each partition's page tables map every page of the other's there,
/// for the kernel alone (read, 2026-12-05). xtask checks this address, and that it maps physical 0,
/// against the kernel's sources at each build (`check_kernel_windows`).
pub const KERNEL_WINDOW: u64 = 0xffff_ffc0_0000_0000;

/// Where seL4 maps, a second time, the gigabyte of physical memory its own image is in
/// ([`Places::kernel_image_gib`]): `PPTR_TOP`, onto `KERNEL_ELF_PADDR_BASE` rounded down to a gigabyte, in
/// 2 MiB leaves a user can't use (`map_kernel_window` and `pte_next`, `src/arch/riscv/kernel/
/// vspace.c`, seL4 at 3338f802). They are in one table, which [`KERNEL_WINDOW`]'s entry for that
/// gigabyte points at too, so a read of it through either window ends at the same leaf: the two
/// differ only in their top-table entries. `copyGlobalMappings` copies both into every address
/// space (read, 2026-12-05). xtask checks this address against `PPTR_TOP` in the kernel's sources
/// at each build (`check_kernel_windows`).
pub const KERNEL_IMAGE_WINDOW: u64 = 0xffff_ffff_8000_0000;

/// What step 1's description, and the pump guard's, take from the machine they are for
/// ([`VIRT`], [`STAR64`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    /// The gigabyte [`KERNEL_IMAGE_WINDOW`] maps, which seL4's image starts in: its physical
    /// address (`PHYS_BASE_RAW`, in the build's generated `devices_gen.h`) rounded down to a
    /// gigabyte. xtask checks it against that header at each build (`check_kernel_windows`).
    pub kernel_image_gib: u64,
    /// The physical address of partition a's IPC buffer, a page of RAM into which a writes a mark:
    /// in [`Places::kernel_image_gib`], which both of seL4's windows onto memory map, through the
    /// same leaves ([`KERNEL_IMAGE_WINDOW`]).
    pub a_page: u64,
    /// The physical address of the lowest page of partition a's thread's stack, a page of RAM into
    /// which a writes the same mark: outside [`Places::kernel_image_gib`], so of seL4's windows only
    /// [`KERNEL_WINDOW`] maps it, in a leaf of a gigabyte, its own.
    pub a_stack: u64,
    /// How far into its page the serial port's scratch register is, where a writes the mark in all
    /// three of its pages, and b's threads read.
    pub scratch: u64,
    /// The physical address of the page that holds the registers of the pump guard's pump side's
    /// clock, a device no other partition is given.
    pub clock: u64,
    /// Whether the pump side maps that page to be written as well as read: whether its driver
    /// for the clock writes a register.
    pub clock_written: bool,
}

impl Places {
    /// Itself, if the addresses are as its fields say, or a build that fails.
    const fn checked(self) -> Self {
        assert!(self.kernel_image_gib.is_multiple_of(1 << 30));
        assert!(self.a_page.is_multiple_of(PAGE) && self.a_stack.is_multiple_of(PAGE));
        assert!(self.clock.is_multiple_of(PAGE) && self.clock != UART_PADDR);
        assert!(self.a_page >> 30 == self.kernel_image_gib >> 30);
        assert!(self.a_stack >> 30 != self.kernel_image_gib >> 30);
        // The description lists the two in address order.
        assert!(self.a_stack > self.a_page);
        self
    }
}

/// QEMU's `virt`, whose kernel's image starts at 0x80200000 (2026-12-05). Each of a's two pages is
/// at the start of an untyped object the initializer was given there, [0xa0000000..0xc0000000) and
/// [0xc0000000..0x100000000) (it lists them when an object's address is in none: debug kernel,
/// 2026-12-05). At an address in none, it stops at boot, and a never said it was up, on either
/// kernel (2026-12-05).
pub const VIRT: Places = Places {
    kernel_image_gib: 0x8000_0000,
    a_page: 0xa000_0000,
    a_stack: 0xc000_0000,
    scratch: tentzhen_ns16550::Mmio::at(tentzhen_ns16550::SCR) as u64,
    // The Goldfish clock, whose driver reads two registers and writes none.
    clock: RTC_PADDR,
    clock_written: false,
}
.checked();

/// The board, as seL4's Star64 platform has it, whose kernel's image starts at 0x40200000
/// (2026-12-25). Each of a's two pages is in the RAM that kernel's build names, 0x40200000 to
/// 0xc010ffff, past the image; that the initializer is given an untyped object at each is `unknown`
/// until it runs there.
pub const STAR64: Places = Places {
    kernel_image_gib: 0x4000_0000,
    a_page: 0x6000_0000,
    a_stack: 0x8000_0000,
    scratch: tentzhen_ns16550::Mmio32::at(tentzhen_ns16550::SCR) as u64,
    // The chip's timer, whose driver sets channel 0 and starts it.
    clock: TIMER_PADDR,
    clock_written: true,
}
.checked();

/// Each thread's stack, in pages.
pub const STACK_PAGES: u64 = 4;

/// The handler's priority is above the probe's, so the handler runs first and is waiting before
/// the probe starts.
pub const FAULT_HANDLER_PRIORITY: u8 = 200;
pub const PROBE_PRIORITY: u8 = 100;
const _: () = assert!(FAULT_HANDLER_PRIORITY > PROBE_PRIORITY);

/// The scheduler domain step 0's threads run in, which step 0's policy names for its partition.
/// Not domain 0, the initializer's (`policy::INITIALIZER_DOMAIN`).
pub const STEP0_DOMAIN: u8 = 1;
const _: () = assert!(STEP0_DOMAIN != policy::INITIALIZER_DOMAIN);

/// How long, in kernel ticks, each turn of [`STEP0_DOMAIN`] lasts in step 0's domain schedule,
/// which runs only that domain, one turn after another. The policy check doesn't read it, and what
/// another length would change is `unknown`.
pub const STEP0_DOMAIN_TICKS: u64 = 1;

/// The scheduler domains step 1's two partitions run in, a's and b's, which step 1's policy names
/// for them. Neither is the initializer's, and they differ: one label to a domain.
pub const STEP1_A_DOMAIN: u8 = 1;
pub const STEP1_B_DOMAIN: u8 = 2;
const _: () = assert!(
    STEP1_A_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP1_B_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP1_A_DOMAIN != STEP1_B_DOMAIN
);

/// How long, in kernel ticks, each turn of step 1's domain schedule lasts: 5 ticks, 10 ms at the
/// 2 ms tick the kernels here are built with (`TIMER_TICK_MS` in their generated configuration,
/// 2026-12-04: seL4's default, which the verified include doesn't set). Partition a prints one
/// line, as its first turn starts, and then only spins; b's threads print later, through the
/// kernel's console on the debug kernel, and a prints nothing then that could land inside their
/// lines. So a turn is to be long enough for a's line, or b's first could land inside it. The debug
/// kernel's QEMU test of step 1 reads every line whole, so a split line fails it; how short a turn
/// could be is `unknown`.
pub const STEP1_DOMAIN_TICKS: u64 = 5;

/// The priority of partition a's thread and of b's first. seL4 runs only the current domain's
/// threads (`chooseThread`, `src/kernel/thread.c`), so it decides nothing between the partitions.
pub const STEP1_PRIORITY: u8 = 100;
/// The priorities of partition b's other four threads that read a page, each below the one before,
/// the first below [`STEP1_PRIORITY`], so b's threads run one at a time, each once the one before
/// is stopped or waits.
pub const STEP1_B_PROBE_PRIORITIES: [u8; 4] = [99, 98, 97, 96];
const _: () = {
    let p = STEP1_B_PROBE_PRIORITIES;
    assert!(p[0] < STEP1_PRIORITY);
    let mut i = 1;
    while i < p.len() {
        assert!(p[i] < p[i - 1]);
        i += 1;
    }
};
/// The priority of partition b's first counter thread, [`Counter::priority`]: below its last
/// thread that reads a page, and each next counter thread's one lower, so they too run one at a
/// time, in the counters' order.
pub const STEP1_B_COUNTER_PRIORITY: u8 = 95;
/// How many counters a thread may read in user mode, one thread of b's for each.
pub const STEP1_COUNTERS: usize = (abi::LAST_COUNTER - abi::FIRST_COUNTER + 1) as usize;
const _: () = {
    let p = STEP1_B_PROBE_PRIORITIES;
    assert!(STEP1_B_COUNTER_PRIORITY < p[p.len() - 1]);
    assert!(STEP1_B_COUNTER_PRIORITY as usize >= STEP1_COUNTERS - 1);
};

/// The scheduler domains the pump guard's two partitions run in, the pump side's and the outside
/// program's, which its policy names for them: neither the initializer's, and they differ.
pub const GUARD1_PUMP_DOMAIN: u8 = 1;
pub const GUARD1_OUTSIDE_DOMAIN: u8 = 2;
const _: () = assert!(
    GUARD1_PUMP_DOMAIN != policy::INITIALIZER_DOMAIN
        && GUARD1_OUTSIDE_DOMAIN != policy::INITIALIZER_DOMAIN
        && GUARD1_PUMP_DOMAIN != GUARD1_OUTSIDE_DOMAIN
);
/// How long, in kernel ticks, each turn of the pump guard's domain schedule lasts: step 1's
/// length, 10 ms. What another length would change is `unknown`.
pub const GUARD1_DOMAIN_TICKS: u64 = STEP1_DOMAIN_TICKS;
/// The priority of each partition's one thread. It decides nothing: see [`STEP1_PRIORITY`].
pub const GUARD1_PRIORITY: u8 = 100;

/// The scheduler domains step 3's three partitions run in, a's, b's and c's, which its policy
/// names for them: none the initializer's, and no two the same.
pub const STEP3_A_DOMAIN: u8 = 1;
pub const STEP3_B_DOMAIN: u8 = 2;
pub const STEP3_C_DOMAIN: u8 = 3;
const _: () = assert!(
    STEP3_A_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP3_B_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP3_C_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP3_A_DOMAIN != STEP3_B_DOMAIN
        && STEP3_A_DOMAIN != STEP3_C_DOMAIN
        && STEP3_B_DOMAIN != STEP3_C_DOMAIN
);
/// Step 3's domain schedule: each domain, in the order the schedule runs them, and how many
/// kernel ticks its turn lasts. The three lengths differ, so that a measure of one can't pass
/// for another's: a's 10 ms, b's 6 ms and c's 4 ms at the 2 ms tick the kernels here are built
/// with ([`STEP1_DOMAIN_TICKS`]), a round of 20 ms.
pub const STEP3_TICKS: [(u8, u64); 3] = [
    (STEP3_A_DOMAIN, 5),
    (STEP3_B_DOMAIN, 3),
    (STEP3_C_DOMAIN, 2),
];
/// The priority of each partition's one thread. It decides nothing: see [`STEP1_PRIORITY`].
pub const STEP3_PRIORITY: u8 = 100;
// The timekeeper finds each next count page this far past the one before ([`partition`]).
const _: () = assert!(abi::COUNT_STRIDE == 2 * PAGE);
const _: () = assert!(abi::TURN_TAKERS == STEP3_TICKS.len() - 1);

/// The scheduler domains step 4's three partitions run in, the console's and then each
/// client's, b's and c's, which its policy names for them: none the initializer's, and no two
/// the same.
pub const STEP4_CONSOLE_DOMAIN: u8 = 1;
pub const STEP4_CLIENT_DOMAINS: [u8; abi::CLIENTS] = [2, 3];
const _: () = assert!(
    STEP4_CONSOLE_DOMAIN != policy::INITIALIZER_DOMAIN
        && STEP4_CLIENT_DOMAINS[0] != policy::INITIALIZER_DOMAIN
        && STEP4_CLIENT_DOMAINS[1] != policy::INITIALIZER_DOMAIN
        && STEP4_CONSOLE_DOMAIN != STEP4_CLIENT_DOMAINS[0]
        && STEP4_CONSOLE_DOMAIN != STEP4_CLIENT_DOMAINS[1]
        && STEP4_CLIENT_DOMAINS[0] != STEP4_CLIENT_DOMAINS[1]
);
/// Step 4's domain schedule: each domain, in the order the schedule runs them, and how many
/// kernel ticks its turn lasts: a tick each, a round of three. A client's request waits for
/// the console's next turn, and the reply for the client's.
pub const STEP4_TICKS: [(u8, u64); 3] = [
    (STEP4_CONSOLE_DOMAIN, 1),
    (STEP4_CLIENT_DOMAINS[0], 1),
    (STEP4_CLIENT_DOMAINS[1], 1),
];
/// The priority of each partition's one thread. It decides nothing: see [`STEP1_PRIORITY`].
pub const STEP4_PRIORITY: u8 = 100;
/// What each of step 4's clients' channels shows, b's and then c's: the letter the client is
/// told is its partition's, which the console marks its lines with, and the names of the
/// console's files in its root. With the pages a partition maps, it is the partition's
/// namespace, which step 4's policy names for it.
pub const STEP4_SHOWS: [(u8, &[&str]); abi::CLIENTS] =
    [(b'b', &["cons", "hello"]), (b'c', &["cons"])];
/// The same the other way round, for the control: b's channel shows `cons` alone, and c's
/// `cons` and `hello`.
pub const STEP4_TURNED_SHOWS: [(u8, &[&str]); abi::CLIENTS] =
    [(b'b', &["cons"]), (b'c', &["cons", "hello"])];
// A partition finds each next page it shares this far past the one before ([`partition`]).
const _: () = assert!(abi::CHANNEL_STRIDE == 2 * PAGE);
// What step 4's threads are told is in the register [`partition`] puts a counter's number in.
const _: () = assert!(abi::ARG_VIEWS == abi::ARG_COUNTER && abi::ARG_NAME == abi::ARG_COUNTER);

/// Each thread's CNode holds two slots: step 0's threads use slot [`abi::FAULT_ENDPOINT_SLOT`],
/// and step 1's none.
const CNODE_BITS: u8 = 1;

/// The sizes of seL4's objects in log2 bytes, for 64-bit RISC-V without MCS, from libsel4's
/// `sel4_arch_include/riscv64/sel4/sel4_arch/constants.h` and `arch_include/riscv/sel4/arch/
/// constants.h` (seL4 at 3338f802): a TCB is 10 bits, 11 with the FPU (`CONFIG_HAVE_FPU`); an
/// endpoint 4; a CNode slot 5; a page and a page table 12. That they are right is `tested` by
/// the boot: the initializer asserts each object's size as it creates it.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub tcb: u8,
}

const ENDPOINT_BITS: u8 = 4;
const SLOT_BITS: u8 = 5;
const PAGE_TABLE_BITS: u8 = 12;

impl Sizes {
    pub fn new(fpu: bool) -> Self {
        Self {
            tcb: if fpu { 11 } else { 10 },
        }
    }

    fn of(&self, object: &Object<Data>) -> Result<u8, String> {
        Ok(match object {
            Object::Frame(frame) => frame.size_bits,
            Object::PageTable(_) => PAGE_TABLE_BITS,
            Object::Tcb(_) => self.tcb,
            Object::CNode(cnode) => cnode.size_bits + SLOT_BITS,
            Object::Endpoint => ENDPOINT_BITS,
            other => return Err(format!("no size for {other:?}")),
        })
    }
}

/// A partition's ELF image, as far as the description needs it.
#[derive(Clone, Debug)]
pub struct Image {
    /// Its name in `add-spec`'s fill directory.
    pub file: String,
    pub entry: u64,
    pub segments: Vec<Segment>,
}

/// One loadable segment.
#[derive(Clone, Debug)]
pub struct Segment {
    pub vaddr: u64,
    pub mem_size: u64,
    pub offset: u64,
    pub file_size: u64,
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl Image {
    /// Reads a 64-bit little-endian RISC-V executable's loadable segments.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Self, String> {
        let elf = ElfFile64::<LittleEndian>::parse(bytes).map_err(|e| format!("{file}: {e}"))?;
        let endian = elf.endian();
        let header = elf.elf_header();
        if header.e_machine(endian) != elf::EM_RISCV {
            return Err(format!("{file}: not a RISC-V ELF"));
        }
        if header.e_type(endian) != elf::ET_EXEC {
            return Err(format!("{file}: not an executable"));
        }
        let mut segments = Vec::new();
        for ph in elf.elf_program_headers() {
            if ph.p_type(endian) != elf::PT_LOAD {
                continue;
            }
            let flags = ph.p_flags(endian);
            segments.push(Segment {
                vaddr: ph.p_vaddr(endian),
                mem_size: ph.p_memsz(endian),
                offset: ph.p_offset(endian),
                file_size: ph.p_filesz(endian),
                read: flags.0 & elf::PF_R.0 != 0,
                write: flags.0 & elf::PF_W.0 != 0,
                execute: flags.0 & elf::PF_X.0 != 0,
            });
        }
        Ok(Self {
            file: file.to_string(),
            entry: header.e_entry(endian),
            segments,
        })
    }
}

/// Where step 0's description puts each thread's pieces, for its tests.
#[derive(Clone, Copy, Debug)]
pub struct ThreadLayout {
    pub stack_bottom: u64,
    pub stack_top: u64,
    pub ipc_buffer: u64,
}

/// Where step 0's description maps things.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub fault_handler: ThreadLayout,
    pub probe: ThreadLayout,
    pub uart: u64,
}

/// Where step 1's description puts each partition's threads' pieces, where partition a maps the
/// serial port, and the reads partition b's threads try, of pages and of counters, for its tests:
/// b's threads that read a page in the order of their probes, and its counter threads in the
/// counters' order.
#[derive(Clone, Copy, Debug)]
pub struct Step1Layout {
    pub a: ThreadLayout,
    pub b: [ThreadLayout; 5],
    pub uart: u64,
    pub probes: [Probe; 5],
    /// b's counter threads' pieces, in the counters' order.
    pub b_counters: [ThreadLayout; STEP1_COUNTERS],
    pub counters: [Counter; STEP1_COUNTERS],
}

/// Where the pump guard's stage 1 description puts each partition's thread's pieces, and where
/// each partition maps what it shares or holds, for its tests.
#[derive(Clone, Copy, Debug)]
pub struct Guard1Layout {
    pub pump: ThreadLayout,
    pub outside: ThreadLayout,
    /// Where the pump side maps the controller's serial port.
    pub uart: u64,
    /// Where the pump side maps its clock.
    pub clock: u64,
    /// Where the pump side maps the status page, to read and write.
    pub pump_page: u64,
    /// Where the outside program maps the status page, to read.
    pub outside_page: u64,
}

/// Where step 3's description puts each partition's thread's pieces, and where each partition
/// maps what it holds or shares, for its tests.
#[derive(Clone, Copy, Debug)]
pub struct Step3Layout {
    pub a: ThreadLayout,
    /// b's thread's pieces, then c's.
    pub takers: [ThreadLayout; abi::TURN_TAKERS],
    /// Where a maps the serial port.
    pub uart: u64,
    /// Where a maps its clock.
    pub clock: u64,
    /// Where a maps b's count page, and then c's, each to read.
    pub read_at: [u64; abi::TURN_TAKERS],
    /// Where b maps its own count page, and c its own, each to read and write.
    pub counted_at: [u64; abi::TURN_TAKERS],
}

/// Where step 4's description puts each partition's thread's pieces, and where each partition
/// maps what it holds or shares, for its tests.
#[derive(Clone, Copy, Debug)]
pub struct Step4Layout {
    pub console: ThreadLayout,
    /// b's thread's pieces, then c's.
    pub clients: [ThreadLayout; abi::CLIENTS],
    /// Where the console maps the serial port.
    pub uart: u64,
    /// Where the console maps b's page, and then c's, each to read.
    pub heard_at: [u64; abi::CLIENTS],
    /// Where the console maps its own page for b, and then for c, each to read and write.
    pub answered_at: [u64; abi::CLIENTS],
    /// Where b maps its own page, and c its own, each to read and write.
    pub asked_at: [u64; abi::CLIENTS],
    /// Where b maps the console's page for it, and c the console's for it, each to read.
    pub told_at: [u64; abi::CLIENTS],
}

/// One thing a thread tries in the pump guard's Takeover: the thread's TCB's name, which the debug
/// kernel prints with a fault no handler takes; its role, which says what it tries
/// ([`abi::ROLE_TAKEOVER_STORE`]); and for a store or a load the address, which is 0 for the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub tcb: String,
    pub role: u64,
    pub at: u64,
}

/// Where the pump guard's Takeover's description maps things, and what its outside partition's
/// threads try, in the order of their priorities, the highest first.
#[derive(Clone, Debug)]
pub struct TakeoverLayout {
    /// Where the pump side maps the controller's serial port. The outside partition maps nothing
    /// there, but in the control, where it maps the port there too.
    pub uart: u64,
    /// Where the outside partition maps the status page, to read.
    pub outside_page: u64,
    pub attempts: Vec<Attempt>,
}

/// A counter one of partition b's threads tries to read ([`abi::ROLE_B_COUNTER`]), by its CSR
/// number, from [`abi::FIRST_COUNTER`] to [`abi::LAST_COUNTER`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub csr: u64,
}

impl Counter {
    /// Each counter a thread may read in user mode, in the order of their CSR numbers.
    pub fn all() -> [Counter; STEP1_COUNTERS] {
        std::array::from_fn(|i| Counter {
            csr: abi::FIRST_COUNTER + i as u64,
        })
    }

    /// Its name in the RISC-V manual's table of CSRs ([`abi::FIRST_COUNTER`]).
    pub fn name(self) -> String {
        match self.csr - abi::FIRST_COUNTER {
            0 => "cycle".to_string(),
            1 => "time".to_string(),
            2 => "instret".to_string(),
            n => format!("hpmcounter{n}"),
        }
    }

    /// Its thread's TCB's name, which the debug kernel prints with a fault no handler takes.
    pub fn tcb(self) -> String {
        format!("b_tcb_{}", self.name())
    }

    /// Its thread's priority: [`STEP1_B_COUNTER_PRIORITY`] for the first, one less for each after.
    pub fn priority(self) -> u8 {
        STEP1_B_COUNTER_PRIORITY - (self.csr - abi::FIRST_COUNTER) as u8
    }
}

/// A read one of partition b's threads tries at its start, of a page of partition a's that b
/// doesn't map: the thread's TCB's name, which the debug kernel prints with a fault no handler
/// takes; where the description tells it the page is ([`abi::ARG_PAGE`]); and the address it
/// reads, the page's byte at the serial port's scratch register's offset ([`Places::scratch`]): of the port, its
/// scratch register, and of a's IPC buffer and its stack's lowest page, the byte a writes the same
/// mark into (`tentzhen-step1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    pub tcb: &'static str,
    pub page: u64,
    pub reads: u64,
}

impl Probe {
    fn new(tcb: &'static str, page: u64, places: &Places) -> Self {
        Self {
            tcb,
            page,
            reads: page + places.scratch,
        }
    }
}

/// The first virtual address seL4 maps nothing at for a user, on 64-bit RISC-V with Sv39
/// (`seL4_UserTop`, `libsel4/sel4_arch_include/riscv64/sel4/sel4_arch/constants.h`, at 3338f802).
const USER_TOP: u64 = 0x3f_ffff_f000;

/// One page of the image: its rights and what fills it.
#[derive(Default)]
struct ImagePage {
    rights: Option<(bool, bool, bool)>,
    fill: Vec<FillEntry<FillEntryContentFileOffset>>,
}

/// The image's pages, each with its segment's rights. A page two segments with different rights
/// would share is refused, as is a page both writable and executable.
fn image_pages(image: &Image) -> Result<BTreeMap<u64, ImagePage>, String> {
    let mut pages: BTreeMap<u64, ImagePage> = BTreeMap::new();
    let mut spans = Vec::new();
    for s in image.segments.iter().filter(|s| s.mem_size > 0) {
        if s.file_size > s.mem_size {
            return Err(format!("segment at {:#x}: more file than memory", s.vaddr));
        }
        let Some(end) = s.vaddr.checked_add(s.mem_size) else {
            return Err(format!(
                "segment at {:#x}: runs past the address space",
                s.vaddr
            ));
        };
        spans.push((s.vaddr, end));
        if s.write && s.execute {
            return Err(format!(
                "segment at {:#x}: writable and executable",
                s.vaddr
            ));
        }
        let rights = (s.read, s.write, s.execute);
        let mut page = s.vaddr / PAGE * PAGE;
        while page < end {
            let p = pages.entry(page).or_default();
            match p.rights {
                Some(r) if r != rights => {
                    return Err(format!(
                        "page {page:#x}: segments with different rights share it"
                    ));
                }
                _ => p.rights = Some(rights),
            }
            let lo = page.max(s.vaddr);
            let hi = (page + PAGE).min(s.vaddr + s.file_size);
            if lo < hi {
                p.fill.push(FillEntry {
                    range: (lo - page)..(hi - page),
                    content: FillEntryContent::Data(FillEntryContentFileOffset {
                        file: image.file.clone(),
                        file_offset: s.offset + (lo - s.vaddr),
                    }),
                });
            }
            page += PAGE;
        }
    }
    // Segments' memory overlaps nowhere, so neither do their fills.
    spans.sort();
    if let Some(w) = spans.windows(2).find(|w| w[0].1 > w[1].0) {
        return Err(format!(
            "segments at {:#x} and {:#x} overlap",
            w[0].0, w[1].0
        ));
    }
    for p in pages.values_mut() {
        p.fill.sort_by_key(|f| f.range.start);
    }
    Ok(pages)
}

struct Builder {
    objects: Vec<NamedObject<Data>>,
}

impl Builder {
    fn add(&mut self, name: impl Into<String>, object: Object<Data>) -> ObjectId {
        let id = ObjectId(self.objects.len().try_into().unwrap());
        self.objects.push(NamedObject {
            name: Some(name.into()),
            object,
        });
        id
    }

    fn frame(&mut self, name: impl Into<String>, paddr: Option<u64>, fill: Data) -> ObjectId {
        self.add(
            name,
            Object::Frame(obj::Frame {
                size_bits: PAGE_BITS,
                paddr: paddr.map(Word),
                init: fill,
            }),
        )
    }

    /// Sv39's three levels of page tables for `maps`, each a 4 KiB frame at a virtual address.
    fn page_tables(
        &mut self,
        prefix: &str,
        maps: &BTreeMap<u64, cap::Frame>,
    ) -> Result<ObjectId, String> {
        let mut tree: BTreeMap<u64, BTreeMap<u64, BTreeMap<u64, cap::Frame>>> = BTreeMap::new();
        for (&vaddr, frame) in maps {
            // seL4 refuses a page that reaches its USER_TOP (`vtop >= USER_TOP`, in
            // `src/arch/riscv/kernel/vspace.c`).
            if vaddr % PAGE != 0 || vaddr > USER_TOP - PAGE {
                return Err(format!("can't map a page at {vaddr:#x}"));
            }
            let index = |level: u32| (vaddr >> (12 + 9 * (2 - level))) & 0x1ff;
            tree.entry(index(0))
                .or_default()
                .entry(index(1))
                .or_default()
                .insert(index(2), frame.clone());
        }
        let mut root_slots = Vec::new();
        for (i0, middle) in tree {
            let mut middle_slots = Vec::new();
            for (i1, leaves) in middle {
                let leaf_slots = leaves
                    .into_iter()
                    .map(|(i2, frame)| entry(i2, Cap::Frame(frame)))
                    .collect();
                let base = (i0 << 30) | (i1 << 21);
                let leaf = self.add(format!("{prefix}pt_{base:#x}"), page_table(2, leaf_slots));
                middle_slots.push(entry(i1, Cap::PageTable(cap::PageTable { object: leaf })));
            }
            let middle = self.add(
                format!("{prefix}pt_{:#x}_l1", i0 << 30),
                page_table(1, middle_slots),
            );
            root_slots.push(entry(i0, Cap::PageTable(cap::PageTable { object: middle })));
        }
        Ok(self.add(format!("{prefix}vspace"), page_table(0, root_slots)))
    }

    /// Sorts the objects into the initializer's order and renumbers every capability to match.
    fn finish(self, sizes: &Sizes) -> Result<InputSpec, String> {
        let mut keyed = Vec::new();
        for (old, named) in self.objects.into_iter().enumerate() {
            let paddr = named.object.paddr().map(|w| w.0);
            let size = sizes.of(&named.object)?;
            keyed.push(((paddr.is_none(), paddr, Reverse(size)), old, named));
        }
        keyed.sort_by_key(|(key, old, _)| (*key, *old));
        let mut renumber = vec![ObjectId(0); keyed.len()];
        for (new, (_, old, _)) in keyed.iter().enumerate() {
            renumber[*old] = ObjectId(new.try_into().unwrap());
        }
        let mut objects: Vec<NamedObject<Data>> = keyed.into_iter().map(|(_, _, n)| n).collect();
        for named in &mut objects {
            let slots = match &mut named.object {
                Object::CNode(o) => &mut o.slots,
                Object::Tcb(o) => &mut o.slots,
                Object::PageTable(o) => &mut o.slots,
                _ => continue,
            };
            for e in slots {
                let old: usize = e.cap.obj().into();
                e.cap.set_obj(renumber[old]);
            }
        }
        let n = objects.len();
        Ok(Spec {
            objects,
            irqs: Vec::new(),
            domain_schedule: None,
            domain_set_start: None,
            domain_idx_shift: None,
            asid_slots: Vec::new(),
            root_objects: ObjectId(0)..ObjectId(n.try_into().unwrap()),
            untyped_covers: Vec::new(),
            cached_orig_cap_slots: None,
            log_level: None,
        })
    }
}

fn entry(slot: u64, cap: Cap) -> CapTableEntry {
    CapTableEntry {
        slot: CapSlot(slot.try_into().unwrap()),
        cap,
    }
}

fn page_table(level: u8, slots: Vec<CapTableEntry>) -> Object<Data> {
    Object::PageTable(obj::PageTable {
        x86_ept: false,
        is_root: level == 0,
        level: Some(level),
        slots,
    })
}

fn rights(read: bool, write: bool) -> Rights {
    Rights {
        read,
        write,
        grant: false,
        grant_reply: false,
    }
}

fn no_fill() -> Data {
    Fill {
        entries: Vec::new(),
    }
}

/// A thread [`partition`] makes.
struct Thread<'a> {
    name: &'a str,
    role: u64,
    priority: u8,
    /// The capabilities its CNode holds.
    caps: Vec<CapTableEntry>,
    /// Its fault endpoint's slot in its CNode, or 0, a null capability pointer: then a fault of its
    /// own stops it.
    fault_endpoint: u64,
    /// Where a page is that it is to try to read and doesn't map, or 0 ([`abi::ARG_PAGE`]).
    probe: u64,
    /// The CSR number of a counter it is to try to read, or 0 ([`abi::ARG_COUNTER`]). For
    /// step 4's threads it is what that register tells them: the console its channels' views
    /// ([`abi::ARG_VIEWS`]), a client its partition's letter ([`abi::ARG_NAME`]).
    counter: u64,
    /// The physical address its IPC buffer's frame is to be at, if one is given.
    ipc_paddr: Option<u64>,
    /// The physical address its stack's lowest page's frame is to be at, if one is given. The
    /// thread is then told that page's address, to write a mark into, in place of a page to try to
    /// read ([`abi::ARG_PAGE`]), so it may have only one of the two.
    stack_paddr: Option<u64>,
    /// Which of its partition's [`Extra`] frames it is told the address of in [`abi::ARG_PAGE`],
    /// if any: then it may have neither of the two above.
    page: Option<usize>,
    /// Which of them it is told the address of in [`abi::ARG_CLOCK`], if any: then it may have no
    /// counter to read, which is that register too.
    clock: Option<usize>,
    /// How many pages its stack has: [`STACK_PAGES`], but for the brain's parts.
    stack: u64,
}

/// A frame [`partition`] maps besides the partition's own: a device's, or one another partition
/// maps too. It is mapped to be read, and not executed.
struct Extra {
    frame: ObjectId,
    write: bool,
    /// A mark only, on RISC-V: see the module's doc.
    cached: bool,
}

/// One partition, its objects' names starting with `prefix`: an address space mapped from `image`;
/// the serial port's frame, `uart`, if it is given; and for each of `threads` a stack, an IPC
/// buffer and a CNode; and each of `extras`. Its threads run in `domain`. Returns where each
/// thread's pieces are, in `threads`' order, where the serial port is mapped, or 0 if it isn't,
/// and where each of `extras` is mapped, in their order.
fn partition(
    b: &mut Builder,
    prefix: &str,
    image: &Image,
    threads: Vec<Thread>,
    uart: Option<ObjectId>,
    extras: &[Extra],
    domain: u8,
) -> Result<(Vec<ThreadLayout>, u64, Vec<u64>), String> {
    let pages = image_pages(image)?;
    let image_end = pages.keys().next_back().map_or(0, |p| p + PAGE);
    let in_image = |a: u64| pages.contains_key(&(a / PAGE * PAGE));
    if !in_image(image.entry) || !pages[&(image.entry / PAGE * PAGE)].rights.unwrap().2 {
        return Err(format!(
            "entry {:#x} isn't in an executable page",
            image.entry
        ));
    }

    let mut maps: BTreeMap<u64, cap::Frame> = BTreeMap::new();
    for (&vaddr, page) in &pages {
        let (read, write, execute) = page.rights.unwrap();
        let frame = b.frame(
            format!("{prefix}image_{vaddr:#x}"),
            None,
            Fill {
                entries: page.fill.clone(),
            },
        );
        maps.insert(
            vaddr,
            cap::Frame {
                object: frame,
                rights: rights(read, write),
                cached: true,
                executable: execute,
            },
        );
    }

    // After the image, an unmapped page; then the serial port, or, in a partition without it, an
    // unmapped page where it would be, and an unmapped page; then for each thread its stack, an
    // unmapped page, its IPC buffer and an unmapped page. A stack of more than [`STACK_PAGES`] has
    // as many unmapped pages below it: nothing looks whether a function's part of the stack fits,
    // and one that is long may begin past a single page. So the port's address is the same in
    // every partition built from one image, whatever its threads, and one that doesn't map the
    // port maps nothing there. After the threads, each extra frame and an unmapped page.
    let port = image_end + PAGE;
    let uart_vaddr = match uart {
        Some(frame) => {
            maps.insert(
                port,
                cap::Frame {
                    object: frame,
                    rights: rights(true, true),
                    // A mark only, on RISC-V: see the module's doc.
                    cached: false,
                    executable: false,
                },
            );
            port
        }
        None => 0,
    };
    let mut cursor = port + 2 * PAGE;
    let mut layouts = Vec::new();
    let mut ipc_caps = Vec::new();
    for t in &threads {
        if t.stack > STACK_PAGES {
            cursor += t.stack * PAGE;
        }
        let stack_bottom = cursor;
        for i in 0..t.stack {
            let paddr = if i == 0 { t.stack_paddr } else { None };
            let frame = b.frame(format!("{prefix}stack_{}_{i}", t.name), paddr, no_fill());
            maps.insert(
                stack_bottom + i * PAGE,
                cap::Frame {
                    object: frame,
                    rights: rights(true, true),
                    cached: true,
                    executable: false,
                },
            );
        }
        let stack_top = stack_bottom + t.stack * PAGE;
        let ipc_buffer = stack_top + PAGE;
        let ipc_frame = b.frame(
            format!("{prefix}ipc_buffer_{}", t.name),
            t.ipc_paddr,
            no_fill(),
        );
        let ipc_cap = cap::Frame {
            object: ipc_frame,
            rights: rights(true, true),
            cached: true,
            executable: false,
        };
        maps.insert(ipc_buffer, ipc_cap.clone());
        cursor = ipc_buffer + 2 * PAGE;
        layouts.push(ThreadLayout {
            stack_bottom,
            stack_top,
            ipc_buffer,
        });
        ipc_caps.push(ipc_cap);
    }
    let mut extra_vaddrs = Vec::new();
    for extra in extras {
        maps.insert(
            cursor,
            cap::Frame {
                object: extra.frame,
                rights: rights(true, extra.write),
                cached: extra.cached,
                executable: false,
            },
        );
        extra_vaddrs.push(cursor);
        cursor += 2 * PAGE;
    }
    let vspace = b.page_tables(prefix, &maps)?;

    let mut cnodes = Vec::new();
    for t in &threads {
        cnodes.push(b.add(
            format!("{prefix}cnode_{}", t.name),
            Object::CNode(obj::CNode {
                size_bits: CNODE_BITS,
                slots: t.caps.clone(),
            }),
        ));
    }
    for ((t, layout), (cnode, ipc)) in threads
        .iter()
        .zip(&layouts)
        .zip(cnodes.into_iter().zip(ipc_caps))
    {
        let mut gprs = vec![Word(0); abi::ARGS];
        gprs[abi::ARG_ROLE] = Word(t.role);
        gprs[abi::ARG_IPC_BUFFER] = Word(layout.ipc_buffer);
        gprs[abi::ARG_UART] = Word(uart_vaddr);
        let extra = |which: usize| {
            extra_vaddrs.get(which).copied().ok_or(format!(
                "{prefix}{}: no extra frame {which} in its partition",
                t.name
            ))
        };
        gprs[abi::ARG_COUNTER] = Word(match t.clock {
            None => t.counter,
            Some(which) if t.counter == 0 => extra(which)?,
            Some(_) => {
                return Err(format!(
                    "{prefix}{}: a counter and a clock, both in a4",
                    t.name
                ));
            }
        });
        gprs[abi::ARG_PAGE] = Word(match (t.stack_paddr, t.page) {
            (None, None) => t.probe,
            (Some(_), None) if t.probe == 0 => layout.stack_bottom,
            (None, Some(which)) if t.probe == 0 => extra(which)?,
            _ => {
                return Err(format!(
                    "{prefix}{}: more than one of a fixed stack, a page to read and a page it shares, in a3",
                    t.name
                ));
            }
        });
        b.add(
            format!("{prefix}tcb_{}", t.name),
            Object::Tcb(obj::Tcb {
                slots: vec![
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_CSPACE,
                        cap: Cap::CNode(cap::CNode {
                            object: cnode,
                            guard: Word(0),
                            guard_size: 64 - CNODE_BITS,
                        }),
                    },
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_VSPACE,
                        cap: Cap::PageTable(cap::PageTable { object: vspace }),
                    },
                    CapTableEntry {
                        slot: obj::Tcb::SLOT_IPC_BUFFER,
                        cap: Cap::Frame(ipc),
                    },
                ],
                extra: Box::new(obj::TcbExtraInfo {
                    ipc_buffer_addr: Word(layout.ipc_buffer),
                    affinity: Word(0),
                    prio: t.priority,
                    max_prio: 0,
                    // The kernel has no FPU to turn off for a thread.
                    fpu_disabled: false,
                    resume: true,
                    domain: Some(domain),
                    ip: Word(image.entry),
                    sp: Word(layout.stack_top),
                    gprs,
                    master_fault_ep: Some(Word(t.fault_endpoint)),
                }),
            }),
        );
    }
    Ok((layouts, uart_vaddr, extra_vaddrs))
}

/// A domain schedule that runs each of `turns`' domains in turn, for its kernel ticks, from its
/// first entry. The initializer writes it, and starts it last (`init_domain_schedule`,
/// `start_domain_schedule`); seL4 then switches to its first entry at once, and never back to the
/// initializer's domain, which no schedule here runs.
fn schedule(spec: &mut InputSpec, turns: &[(u8, u64)]) {
    spec.domain_schedule = Some(
        turns
            .iter()
            .map(|&(domain, ticks)| DomainSchedEntry {
                domain,
                duration: DomainSchedDuration::Ticks(NonZero::new(ticks).unwrap()),
            })
            .collect(),
    );
    spec.domain_set_start = Some(Word(0));
}

/// Step 0's system, for the partition image `image`, and where it maps things.
pub fn step0(image: &Image, sizes: &Sizes) -> Result<(InputSpec, Layout), String> {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    let endpoint = b.add("fault_endpoint", Object::Endpoint);
    let endpoint_cap = |rights: Rights| {
        vec![entry(
            abi::FAULT_ENDPOINT_SLOT,
            Cap::Endpoint(cap::Endpoint {
                object: endpoint,
                badge: Word(0),
                rights,
            }),
        )]
    };
    // The handler has no fault endpoint (a null capability pointer): a fault of its own stops it.
    let threads = vec![
        Thread {
            name: "fault_handler",
            role: abi::ROLE_FAULT_HANDLER,
            priority: FAULT_HANDLER_PRIORITY,
            caps: endpoint_cap(Rights {
                read: true,
                write: false,
                grant: false,
                grant_reply: false,
            }),
            fault_endpoint: 0,
            probe: 0,
            counter: 0,
            ipc_paddr: None,
            stack_paddr: None,
            page: None,
            clock: None,
            stack: STACK_PAGES,
        },
        Thread {
            name: "probe",
            role: abi::ROLE_PROBE,
            priority: PROBE_PRIORITY,
            caps: endpoint_cap(Rights {
                read: false,
                write: true,
                grant: false,
                grant_reply: true,
            }),
            fault_endpoint: abi::FAULT_ENDPOINT_SLOT,
            probe: 0,
            counter: 0,
            ipc_paddr: None,
            stack_paddr: None,
            page: None,
            clock: None,
            stack: STACK_PAGES,
        },
    ];
    let (layouts, uart, _) = partition(&mut b, "", image, threads, Some(uart), &[], STEP0_DOMAIN)?;
    let layout = Layout {
        fault_handler: layouts[0],
        probe: layouts[1],
        uart,
    };
    let mut spec = b.finish(sizes)?;
    // The schedule runs step 0's domain alone.
    schedule(&mut spec, &[(STEP0_DOMAIN, STEP0_DOMAIN_TICKS)]);
    Ok((spec, layout))
}

/// Step 1's system, for the partition image `image`, on the machine `places` is of: two partitions, `a` and `b`, each its own
/// address space, both from `image`, whose threads the role register tells apart. Partition a holds
/// the serial port, and has one thread, whose IPC buffer is at [`Places::a_page`] and its
/// stack's lowest page at [`Places::a_stack`]. Partition b holds no device. Its first five
/// threads are each told where a page of a's is that b doesn't map, to try to read it ([`Probe`]):
/// b's first thread where a maps the port, at an address b maps nothing at; its second at the
/// port's physical address in the kernel's window onto memory ([`KERNEL_WINDOW`]); its third and
/// fourth at a's IPC buffer's physical address in that window and in the window onto the kernel's
/// image's gigabyte ([`KERNEL_IMAGE_WINDOW`]), which reach it through the same leaf; its fifth at
/// a's stack's lowest page's physical address in the window onto memory, through a leaf of its own.
/// Then b has a thread for each counter a thread may read in user mode, told its CSR number, to try
/// to read it ([`Counter`]). Partition a's thread runs in [`STEP1_A_DOMAIN`], b's in
/// [`STEP1_B_DOMAIN`], and the domain schedule runs the two in turn, a first. No thread has a
/// capability in its CNode, nor a fault endpoint: a fault stops it.
pub fn step1(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, Step1Layout), String> {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    let thread = |name, role, priority, probe| Thread {
        name,
        role,
        priority,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: None,
        page: None,
        clock: None,
        stack: STACK_PAGES,
    };
    let (a, a_uart, _) = partition(
        &mut b,
        "a_",
        image,
        vec![Thread {
            ipc_paddr: Some(places.a_page),
            stack_paddr: Some(places.a_stack),
            ..thread("main", abi::ROLE_A, STEP1_PRIORITY, 0)
        }],
        Some(uart),
        &[],
        STEP1_A_DOMAIN,
    )?;
    let in_image_window = KERNEL_IMAGE_WINDOW + (places.a_page - places.kernel_image_gib);
    let probes = [
        ("b_tcb_main", a_uart),
        ("b_tcb_port_window", KERNEL_WINDOW + UART_PADDR),
        ("b_tcb_ram_window", KERNEL_WINDOW + places.a_page),
        ("b_tcb_ram_image_window", in_image_window),
        ("b_tcb_stack_window", KERNEL_WINDOW + places.a_stack),
    ]
    .map(|(tcb, page)| Probe::new(tcb, page, places));
    let [p0, p1, p2, p3] = STEP1_B_PROBE_PRIORITIES;
    let counters = Counter::all();
    let names: Vec<String> = counters.iter().map(|c| c.name()).collect();
    let mut b_threads = vec![
        thread("main", abi::ROLE_B, STEP1_PRIORITY, probes[0].page),
        thread("port_window", abi::ROLE_B_PROBE, p0, probes[1].page),
        thread("ram_window", abi::ROLE_B_PROBE, p1, probes[2].page),
        thread("ram_image_window", abi::ROLE_B_PROBE, p2, probes[3].page),
        thread("stack_window", abi::ROLE_B_PROBE, p3, probes[4].page),
    ];
    for (c, name) in counters.iter().zip(&names) {
        b_threads.push(Thread {
            counter: c.csr,
            ..thread(name, abi::ROLE_B_COUNTER, c.priority(), 0)
        });
    }
    let (mut b_layouts, _, _) =
        partition(&mut b, "b_", image, b_threads, None, &[], STEP1_B_DOMAIN)?;
    let b_counters = b_layouts.split_off(5);
    let layout = Step1Layout {
        a: a[0],
        b: b_layouts
            .try_into()
            .map_err(|_| "b has five threads that read a page".to_string())?,
        uart: a_uart,
        probes,
        b_counters: b_counters
            .try_into()
            .map_err(|_| "b has a thread for each counter".to_string())?,
        counters,
    };
    let mut spec = b.finish(sizes)?;
    schedule(
        &mut spec,
        &[
            (STEP1_A_DOMAIN, STEP1_DOMAIN_TICKS),
            (STEP1_B_DOMAIN, STEP1_DOMAIN_TICKS),
        ],
    );
    Ok((spec, layout))
}

/// The pump guard's stage 1 system (`docs/pump-guard.md`, "The stages"), for the partition image
/// `image`, on the machine whose `places` these are: two partitions, each its own address space,
/// both from `image`, each with one thread, which the role register tells apart. The pump side,
/// `pump_`, holds the controller's serial port, to read and write, and its clock
/// ([`Places::clock`]): on QEMU mapped to be read alone, which is all its driver does there, and
/// on the board to be written too, since its driver there sets the timer's channel and starts
/// it. The outside program, `outside_`, holds no device. One page of RAM, the
/// status page, is in both: the pump side maps it to read and write, and the outside program to
/// read. Each thread is told where its partition maps the page, and the pump side's where the
/// port and the clock are. The pump side's thread runs in [`GUARD1_PUMP_DOMAIN`], the outside
/// program's in [`GUARD1_OUTSIDE_DOMAIN`], and the domain schedule runs the two in turn, the pump
/// side first. No thread has a capability in its CNode, nor a fault endpoint: a fault stops it.
pub fn guard1(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, Guard1Layout), String> {
    let (spec, pump, uart, pump_extras, outside, outside_page) =
        guard1_with(image, sizes, places, Outside::Honest)?;
    let layout = Guard1Layout {
        pump,
        outside: outside[0],
        uart,
        clock: pump_extras[1],
        pump_page: pump_extras[0],
        outside_page,
    };
    Ok((spec, layout))
}

/// What the pump guard's outside partition runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outside {
    /// The outside program: one thread, which reads the status page.
    Honest,
    /// The Takeover's threads ([`TAKEOVER`]), which stand in for it.
    Swapped,
    /// The Takeover's threads, in a partition that maps the controller's port too: the control.
    HoldsThePort,
}

/// What each of the Takeover's threads is named and tries, the highest priority first: the first
/// has [`GUARD1_PRIORITY`], and each after it one less.
const TAKEOVER: [(&str, u64, Tries); 11] = [
    ("write_page", abi::ROLE_TAKEOVER_STORE, Tries::Page),
    ("write_port", abi::ROLE_TAKEOVER_STORE, Tries::Port),
    (
        "write_port_window",
        abi::ROLE_TAKEOVER_STORE,
        Tries::Window(UART_PADDR),
    ),
    ("read_port", abi::ROLE_TAKEOVER_LOAD, Tries::Port),
    (
        "read_port_window",
        abi::ROLE_TAKEOVER_LOAD,
        Tries::Window(UART_PADDR),
    ),
    (
        "write_clock_window",
        abi::ROLE_TAKEOVER_STORE,
        Tries::ClockWindow,
    ),
    (
        "read_clock_window",
        abi::ROLE_TAKEOVER_LOAD,
        Tries::ClockWindow,
    ),
    ("time", abi::ROLE_TAKEOVER_TIME, Tries::Nowhere),
    ("call", abi::ROLE_TAKEOVER_CALL, Tries::Nowhere),
    ("console", abi::ROLE_TAKEOVER_CONSOLE, Tries::Nowhere),
    ("spin", abi::ROLE_TAKEOVER_SPIN, Tries::Nowhere),
];
const _: () = assert!(TAKEOVER.len() <= GUARD1_PRIORITY as usize);
const _: () = assert!(abi::TAKEOVER_SLOTS == 1 << CNODE_BITS);

/// Where a Takeover thread's store or load goes.
#[derive(Clone, Copy)]
enum Tries {
    /// The status page, where the outside partition maps it, to read.
    Page,
    /// Where the pump side maps the controller's port, its first register: what it sends
    /// through, and receives through.
    Port,
    /// A device's physical address in the kernel's window onto memory ([`KERNEL_WINDOW`]).
    Window(u64),
    /// The pump side's clock's physical address ([`Places::clock`]) in that window.
    ClockWindow,
    /// It neither stores nor loads.
    Nowhere,
}

/// The pump guard's stage 1 system with its outside program swapped for threads that each try one
/// thing it is not allowed (`docs/pump-guard.md`, "The stages", stage 1's Takeover): [`guard1`]'s
/// pump side, unchanged, and an outside partition that maps what [`guard1`]'s does, the status
/// page to read and no device, with a thread for each of [`TAKEOVER`] in place of the outside
/// program's one. Each has a stack, an IPC buffer and an empty CNode of its own, and no fault
/// endpoint, in the outside program's domain. So it is held to [`guard1`]'s policy, whose label
/// for the outside program takes every object named `outside_`.
///
/// With `holds_the_port`, the outside partition maps the controller's port as well, where the
/// pump side does, to read and write: a control, which [`guard1`]'s policy refuses, and in which
/// the stores and loads at that address are to return.
pub fn guard1_takeover(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
    holds_the_port: bool,
) -> Result<(InputSpec, TakeoverLayout), String> {
    let outside = if holds_the_port {
        Outside::HoldsThePort
    } else {
        Outside::Swapped
    };
    let (spec, _, uart, _, _, outside_page) = guard1_with(image, sizes, places, outside)?;
    let attempts = TAKEOVER
        .iter()
        .map(|&(name, role, tries)| Attempt {
            tcb: format!("outside_tcb_{name}"),
            role,
            at: match tries {
                Tries::Page => outside_page,
                Tries::Port => uart,
                Tries::Window(paddr) => KERNEL_WINDOW + paddr,
                Tries::ClockWindow => KERNEL_WINDOW + places.clock,
                Tries::Nowhere => 0,
            },
        })
        .collect();
    let layout = TakeoverLayout {
        uart,
        outside_page,
        attempts,
    };
    Ok((spec, layout))
}

/// The pump guard's stage 1 system with `outside` in its outside partition. Returns the spec,
/// the pump side's thread's pieces, where it maps the port, where it maps its extra frames, the
/// status page and then the clock, the outside partition's threads' pieces, and where that
/// partition maps the status page.
#[allow(clippy::type_complexity)]
fn guard1_with(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
    outside: Outside,
) -> Result<
    (
        InputSpec,
        ThreadLayout,
        u64,
        Vec<u64>,
        Vec<ThreadLayout>,
        u64,
    ),
    String,
> {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    let clock = b.frame("clock", Some(places.clock), no_fill());
    let status = b.frame("status_page", None, no_fill());
    let thread = |name, role, priority, page, clock| Thread {
        name,
        role,
        priority,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: 0,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: None,
        page,
        clock,
        stack: STACK_PAGES,
    };
    let (pump, pump_uart, pump_extras) = partition(
        &mut b,
        "pump_",
        image,
        vec![thread(
            "main",
            abi::ROLE_PUMP_SIDE,
            GUARD1_PRIORITY,
            Some(0),
            Some(1),
        )],
        Some(uart),
        &[
            Extra {
                frame: status,
                write: true,
                cached: true,
            },
            Extra {
                frame: clock,
                write: places.clock_written,
                cached: false,
            },
        ],
        GUARD1_PUMP_DOMAIN,
    )?;
    let threads = match outside {
        Outside::Honest => vec![thread(
            "main",
            abi::ROLE_OUTSIDE,
            GUARD1_PRIORITY,
            Some(0),
            None,
        )],
        Outside::Swapped | Outside::HoldsThePort => TAKEOVER
            .iter()
            .zip(0..)
            .map(|(&(name, role, tries), below)| {
                let priority = GUARD1_PRIORITY - below;
                match tries {
                    Tries::Page => thread(name, role, priority, Some(0), None),
                    Tries::Port => Thread {
                        probe: pump_uart,
                        ..thread(name, role, priority, None, None)
                    },
                    Tries::Window(paddr) => Thread {
                        probe: KERNEL_WINDOW + paddr,
                        ..thread(name, role, priority, None, None)
                    },
                    Tries::ClockWindow => Thread {
                        probe: KERNEL_WINDOW + places.clock,
                        ..thread(name, role, priority, None, None)
                    },
                    Tries::Nowhere => thread(name, role, priority, None, None),
                }
            })
            .collect(),
    };
    let (outside_threads, _, outside_extras) = partition(
        &mut b,
        "outside_",
        image,
        threads,
        (outside == Outside::HoldsThePort).then_some(uart),
        &[Extra {
            frame: status,
            write: false,
            cached: true,
        }],
        GUARD1_OUTSIDE_DOMAIN,
    )?;
    let mut spec = b.finish(sizes)?;
    schedule(
        &mut spec,
        &[
            (GUARD1_PUMP_DOMAIN, GUARD1_DOMAIN_TICKS),
            (GUARD1_OUTSIDE_DOMAIN, GUARD1_DOMAIN_TICKS),
        ],
    );
    Ok((
        spec,
        pump[0],
        pump_uart,
        pump_extras,
        outside_threads,
        outside_extras[0],
    ))
}

/// Step 3's system (`docs/riscv-computer.md`, "The steps"), for the partition image `image`, on
/// the machine whose `places` these are: three partitions, each its own address space, all from
/// `image`, each with one thread, which the role register tells apart. Partition a, the
/// timekeeper, holds the serial port, to read and write, and a clock ([`Places::clock`]): on
/// QEMU mapped to be read alone, and on the board to be written too, since its driver there sets
/// the timer's channel and starts it. Partitions b and c, the turn takers, hold no device. Two
/// pages of RAM are each in two partitions: b's count page, which b maps to read and write and a
/// to read, and c's, the same for c. Partition a maps b's and then c's
/// [`abi::COUNT_STRIDE`] apart, and its thread is told where the first is; b's and c's are each
/// told where its own is. Each partition's thread runs in a domain of its own, and the domain
/// schedule runs them in turn, a's first, each for its own number of ticks ([`STEP3_TICKS`]).
/// No thread has a capability in its CNode, nor a fault endpoint: a fault stops it.
pub fn step3(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, Step3Layout), String> {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    let clock = b.frame("clock", Some(places.clock), no_fill());
    let counts = ["turns_b", "turns_c"].map(|name| b.frame(name, None, no_fill()));
    let thread = |role, clock| Thread {
        name: "main",
        role,
        priority: STEP3_PRIORITY,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: 0,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: None,
        page: Some(0),
        clock,
        stack: STACK_PAGES,
    };
    // The count pages first, in the takers' order, so that the timekeeper's a3 is the first's
    // address; then the clock.
    let mut extras: Vec<Extra> = counts
        .iter()
        .map(|&frame| Extra {
            frame,
            write: false,
            cached: true,
        })
        .collect();
    extras.push(Extra {
        frame: clock,
        write: places.clock_written,
        cached: false,
    });
    let (a, a_uart, a_extras) = partition(
        &mut b,
        "a_",
        image,
        vec![thread(abi::ROLE_TIMEKEEPER, Some(counts.len()))],
        Some(uart),
        &extras,
        STEP3_A_DOMAIN,
    )?;
    let read_at: [u64; abi::TURN_TAKERS] = std::array::from_fn(|i| a_extras[i]);
    if (0..)
        .zip(read_at)
        .any(|(i, at)| at != read_at[0] + i * abi::COUNT_STRIDE)
    {
        return Err(format!(
            "a's count pages are at {read_at:#x?}, not {:#x} apart",
            abi::COUNT_STRIDE
        ));
    }
    let mut takers = Vec::new();
    for (prefix, frame, domain) in [
        ("b_", counts[0], STEP3_B_DOMAIN),
        ("c_", counts[1], STEP3_C_DOMAIN),
    ] {
        let extra = Extra {
            frame,
            write: true,
            cached: true,
        };
        let taker = vec![thread(abi::ROLE_TURN_TAKER, None)];
        let (threads, _, at) = partition(&mut b, prefix, image, taker, None, &[extra], domain)?;
        takers.push((threads[0], at[0]));
    }
    let layout = Step3Layout {
        a: a[0],
        takers: [takers[0].0, takers[1].0],
        uart: a_uart,
        clock: a_extras[counts.len()],
        read_at,
        counted_at: [takers[0].1, takers[1].1],
    };
    let mut spec = b.finish(sizes)?;
    schedule(&mut spec, &STEP3_TICKS);
    Ok((spec, layout))
}

/// Step 4's system (`docs/riscv-computer.md`, "The steps"), for the partition image `image`:
/// three partitions, each its own address space, all from `image`, each with one thread, which
/// the role register tells apart. The console holds the serial port, to read and write. The
/// clients, b and c, hold no device. Four pages of RAM are each in two partitions, a channel
/// of two for each client: the client's page, `asks_b` or `asks_c`, which the client maps to
/// read and write and the console to read, and the console's page for that client, `told_b`
/// or `told_c`, which the console maps to read and write and the client to read. The console
/// maps b's two and then c's, each pair the client's page first, [`abi::CHANNEL_STRIDE`]
/// apart, and its thread is told where the first is; each client maps its own page and then
/// the console's for it, as far apart, and is told where its own is. The console's thread is
/// told besides what each channel shows, in one word, and each client's its partition's
/// letter ([`STEP4_SHOWS`]; `tentzhen-console`, `Views::from_word`). So which channel a client
/// speaks through, and what the console shows it there, are both fixed here, and the program
/// holds neither. Each partition's thread runs in a domain of its own, and the domain schedule
/// runs them in turn, the console's first, a tick each ([`STEP4_TICKS`]). No thread has a
/// capability in its CNode, nor a fault endpoint: a fault stops it.
pub fn step4(image: &Image, sizes: &Sizes) -> Result<(InputSpec, Step4Layout), String> {
    step4_showing(image, sizes, &STEP4_SHOWS)
}

/// [`step4`] with each client's channel showing what `shows` says, b's and then c's: a letter
/// and the names of the console's files. Refused if the console would take no such views
/// (`tentzhen-console`, `views_word`, `Views::from_word`).
pub fn step4_showing(
    image: &Image,
    sizes: &Sizes,
    shows: &[(u8, &[&str]); abi::CLIENTS],
) -> Result<(InputSpec, Step4Layout), String> {
    let views = tentzhen_console::views_word(shows).ok_or(format!(
        "{shows:?}: a file the console has none of, or one twice"
    ))?;
    tentzhen_console::Views::<{ abi::CLIENTS }>::from_word(views)
        .map_err(|e| format!("{shows:?}: no views of the console's: {e:?}"))?;
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    // Each client's page, and the console's for it.
    let channels = [("asks_b", "told_b"), ("asks_c", "told_c")].map(|(asks, told)| {
        (
            b.frame(asks, None, no_fill()),
            b.frame(told, None, no_fill()),
        )
    });
    let thread = |role, told| Thread {
        name: "main",
        role,
        priority: STEP4_PRIORITY,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: 0,
        counter: told,
        ipc_paddr: None,
        stack_paddr: None,
        page: Some(0),
        clock: None,
        stack: STACK_PAGES,
    };
    let shared = |frame, write| Extra {
        frame,
        write,
        cached: true,
    };
    let extras: Vec<Extra> = channels
        .iter()
        .flat_map(|&(asks, told)| [shared(asks, false), shared(told, true)])
        .collect();
    let (console, console_uart, at) = partition(
        &mut b,
        "console_",
        image,
        vec![thread(abi::ROLE_CONSOLE, views)],
        Some(uart),
        &extras,
        STEP4_CONSOLE_DOMAIN,
    )?;
    let apart = |at: &[u64]| {
        (0..)
            .zip(at)
            .all(|(i, &page)| page == at[0] + i * abi::CHANNEL_STRIDE)
    };
    if !apart(&at) {
        return Err(format!(
            "the console's pages are at {at:#x?}, not {:#x} apart",
            abi::CHANNEL_STRIDE
        ));
    }
    let heard_at: [u64; abi::CLIENTS] = std::array::from_fn(|i| at[2 * i]);
    let answered_at: [u64; abi::CLIENTS] = std::array::from_fn(|i| at[2 * i + 1]);
    let mut clients = Vec::new();
    for (((prefix, &(asks, told)), domain), &(name, _)) in ["b_", "c_"]
        .into_iter()
        .zip(&channels)
        .zip(STEP4_CLIENT_DOMAINS)
        .zip(shows)
    {
        let extras = [shared(asks, true), shared(told, false)];
        let client = vec![thread(abi::ROLE_CLIENT, u64::from(name))];
        let (threads, _, at) = partition(&mut b, prefix, image, client, None, &extras, domain)?;
        if !apart(&at) {
            return Err(format!(
                "{prefix}'s pages are at {at:#x?}, not {:#x} apart",
                abi::CHANNEL_STRIDE
            ));
        }
        clients.push((threads[0], at[0], at[1]));
    }
    let layout = Step4Layout {
        console: console[0],
        clients: [clients[0].0, clients[1].0],
        uart: console_uart,
        heard_at,
        answered_at,
        asked_at: [clients[0].1, clients[1].1],
        told_at: [clients[0].2, clients[1].2],
    };
    let mut spec = b.finish(sizes)?;
    schedule(&mut spec, &STEP4_TICKS);
    Ok((spec, layout))
}

/// The domains the brain's parts run in, its panel's, its guard's, its app's and the pretend
/// table's, and how many kernel ticks each has in a round of the schedule, in that order: twelve
/// milliseconds in all, as `firmware/menu` has a round. So a key that the panel takes in its turn
/// is a stop at the table in the same round.
pub const BRAIN_TICKS: [(u8, u64); 4] = [(1, 1), (2, 1), (3, 2), (4, 2)];
const _: () = assert!(BRAIN_TICKS[0].0 != policy::INITIALIZER_DOMAIN);
/// The same with the machine at the end of a serial line ([`brain_on_a_line`]): the panel's, the
/// guard's and the app's. The table is not on the chip, and its time is the guard's.
pub const BRAIN_LINE_TICKS: [(u8, u64); 3] = [(1, 1), (2, 3), (3, 2)];
const _: () = assert!(BRAIN_LINE_TICKS[0].0 != policy::INITIALIZER_DOMAIN);
/// How long a kernel tick is, in nanoseconds: two milliseconds (`KernelTimerTickMS`, which seL4's
/// configurations for both machines leave at its default).
pub const TICK: u64 = 2_000_000;
// A part takes one turn each time it runs, and one that began late in its time, by up to the round
// less [`abi::BRAIN_APART`], still takes its next where its next time begins. That is 3 ms.
const _: () = {
    assert!(one_turn_a_round(&BRAIN_TICKS) && one_turn_a_round(&BRAIN_LINE_TICKS));
};

/// Whether each part's time in the schedule is shorter than [`abi::BRAIN_APART`], and the round is
/// longer than that by a tick at the least.
const fn one_turn_a_round(turns: &[(u8, u64)]) -> bool {
    let (mut at, mut round, mut longest) = (0, 0, 0);
    while at < turns.len() {
        let time = turns[at].1 * TICK;
        round += time;
        if time > longest {
            longest = time;
        }
        at += 1;
    }
    longest < abi::BRAIN_APART && abi::BRAIN_APART + TICK <= round
}

/// The priority of the brain's threads, each alone in its domain but for the Takeover's.
pub const BRAIN_PRIORITY: u8 = 100;
/// Where the diaries of the panel, the guard, the app and the table are in QEMU's memory, a page
/// after another: at fixed addresses, so that whoever looks from outside finds them. It is where
/// step 1 puts a page of partition a's ([`Places::a_page`]). They are in that place on the board
/// too, where nobody looks. With the machine at the end of a line there is no table's.
pub const BRAIN_DIARIES: u64 = VIRT.a_page;

/// Who is in the brain's app's partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrainApp {
    /// The app.
    Honest,
    /// The Takeover: four threads that each try one thing the app is not allowed
    /// ([`BRAIN_TAKEOVER`]), and below them the app that is taken over once its hands are on
    /// someone. The partition maps what the honest one does.
    Taken,
    /// The Takeover's control: the app that is taken over, in a partition that maps the guard's
    /// page for the machine too, to be written.
    Reaches,
}

/// What each of the brain's Takeover's threads but the last is named and tries, the highest
/// priority first.
const BRAIN_TAKEOVER: [(&str, u64, BrainTries); 4] = [
    ("write_look", abi::ROLE_TAKEOVER_STORE, BrainTries::Look),
    ("read_port", abi::ROLE_TAKEOVER_LOAD, BrainTries::Port),
    (
        "read_clock_window",
        abi::ROLE_TAKEOVER_LOAD,
        BrainTries::Clock,
    ),
    ("time", abi::ROLE_TAKEOVER_TIME, BrainTries::Nowhere),
];

/// Where one of them loads or stores.
#[derive(Clone, Copy)]
enum BrainTries {
    /// The guard's page for the app, where the app's partition maps it, to be read.
    Look,
    /// Where the panel maps the serial port.
    Port,
    /// The clock's physical address in the kernel's window onto memory ([`KERNEL_WINDOW`]).
    Clock,
    Nowhere,
}

/// Where the brain's parts find things.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrainLayout {
    /// Where the panel maps the serial port.
    pub uart: u64,
    /// Where the guard maps the port of its line to the machine, or 0 when the machine is in a
    /// partition beside it.
    pub line: u64,
    /// Where each part's first page is, and its clock, or 0 for the app, in [`BRAIN_TICKS`]'s
    /// order. Both are 0 for the table when it is no part of the system.
    pub pages: [u64; 4],
    pub clocks: [u64; 4],
    /// The Takeover's tries, in the order of their priorities, for that system alone.
    pub attempts: Vec<Attempt>,
}

/// The brain that docks to machines (`docs/machine-dock.md`, stage 2), for the partition image
/// `image`: its panel, its guard, its app, and a pretend massage table in the machine's place, each
/// an address space of its own from `image`, in a domain of its own, which the domain schedule runs
/// in that order ([`BRAIN_TICKS`]). The panel alone holds the serial port. The panel, the guard and
/// the table can read a clock, and the app has none. On the board the guard can write it too, since
/// its driver there starts it ([`Places::clock_written`]). Every other thing they share is a page
/// of RAM, or eleven for what the app may read of a person, which one of them maps to be written
/// and one to be read: `firmware/menu`'s `parts` says what each holds. A part's diary is a page no
/// other maps. No thread has a capability in its CNode, nor a fault endpoint: a fault stops it.
pub fn brain(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
    app: BrainApp,
) -> Result<(InputSpec, BrainLayout), String> {
    brain_with(image, sizes, places, app, false, false, Holds::Nothing)
}

/// [`brain`] with the honest app, for the board alone, whose chip has the watchdog: the guard holds
/// the watchdog's first page besides ([`WATCHDOG_PADDR`]), to be read and written, after its other
/// pages and before its clock ([`abi::guard::WATCHDOG`]), and no other part maps it. Its role is
/// the one in which it starts the watchdog and feeds it each turn, and in which it stops for good
/// on purpose once a run has begun ([`abi::ROLE_GUARD_WATCHED`]): this system is for the trial of
/// that alone (`docs/massage-table.md`, "A table with no controllers, step by step"). Nothing else
/// differs, so what each other part may reach is the same.
pub fn brain_watched(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, BrainLayout), String> {
    brain_with(
        image,
        sizes,
        places,
        BrainApp::Honest,
        false,
        false,
        Holds::Watchdog,
    )
}

/// [`brain`] with the honest app, for the board alone, whose chip has the block that makes pulses:
/// the table part holds that block's first page besides ([`PULSES_PADDR`]), to be written, after
/// its other pages and before its clock ([`abi::table::PULSES`]), and no other part maps it. Its
/// role is the one in which it has the block stand still at its first turn and sets its rate while
/// a run is on ([`abi::ROLE_TABLE_PULSES`]): this system is for the trial of that alone
/// (`docs/massage-table.md`, "A table with no controllers, step by step"). Nothing else differs,
/// so what each other part may reach is the same.
pub fn brain_pulsed(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, BrainLayout), String> {
    brain_with(
        image,
        sizes,
        places,
        BrainApp::Honest,
        false,
        false,
        Holds::Pulses,
    )
}

/// What of the board's chip one part of a brain holds besides its pages and the clock: the guard
/// the watchdog, or the table part the pulse block.
#[derive(Clone, Copy, PartialEq)]
enum Holds {
    Nothing,
    Watchdog,
    Pulses,
}

/// The same brain with the machine at the end of a serial line (`docs/machine-dock.md`, "The brain,
/// with the table down a wire"), for the board alone, which has a second port: its panel, its guard
/// and its app, and no table. The guard holds the line's port ([`LINE_PADDR`]), and no other part
/// does. What it says to the machine and what the machine answers are two pages of the guard's own,
/// which no other maps, and it has the table's time in the schedule ([`BRAIN_LINE_TICKS`]).
/// Everything else each of the three has is as in [`brain`].
pub fn brain_on_a_line(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, BrainLayout), String> {
    brain_with(
        image,
        sizes,
        places,
        BrainApp::Honest,
        true,
        false,
        Holds::Nothing,
    )
}

/// [`brain_on_a_line`], for the trial of what fails on the brain's side (`docs/machine-dock.md`,
/// "The trial of the brain's side"): the panel and the guard each have the role in which they stand
/// still on purpose when that trial has them do so ([`abi::ROLE_PANEL_STANDS`],
/// [`abi::ROLE_LINE_GUARD_STANDS`]). Nothing else differs, so what each part may reach is the same.
pub fn brain_on_a_line_stands(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
) -> Result<(InputSpec, BrainLayout), String> {
    brain_with(
        image,
        sizes,
        places,
        BrainApp::Honest,
        true,
        true,
        Holds::Nothing,
    )
}

fn brain_with(
    image: &Image,
    sizes: &Sizes,
    places: &Places,
    app: BrainApp,
    on_a_line: bool,
    stands: bool,
    holds: Holds,
) -> Result<(InputSpec, BrainLayout), String> {
    let mut b = Builder {
        objects: Vec::new(),
    };
    let uart = b.frame("uart", Some(UART_PADDR), no_fill());
    let line = on_a_line.then(|| b.frame("line", Some(LINE_PADDR), no_fill()));
    let clock = b.frame("clock", Some(places.clock), no_fill());
    let device = |held, name, at| (holds == held).then_some((name, at));
    let watchdog = device(Holds::Watchdog, "watchdog", WATCHDOG_PADDR);
    let watchdog = watchdog.map(|(name, at)| b.frame(name, Some(at), no_fill()));
    let pulses = device(Holds::Pulses, "pulses", PULSES_PADDR);
    let pulses = pulses.map(|(name, at)| b.frame(name, Some(at), no_fill()));
    // By their names the policy tells whose the last two are.
    let [said, answer] = match on_a_line {
        true => ["guard_said", "guard_answer"],
        false => ["said", "answer"],
    };
    let [order, wheel, shown, look, said, answer, ask, canvas] = [
        "order", "wheel", "shown", "look", said, answer, "ask", "canvas",
    ]
    .map(|name| b.frame(name, None, no_fill()));
    let person: Vec<ObjectId> = (0..abi::PERSON_PAGES)
        .map(|i| b.frame(format!("person_{i}"), None, no_fill()))
        .collect();
    let parts = ["panel_", "guard_", "app_", "table_"];
    let turns: &[(u8, u64)] = match on_a_line {
        true => &BRAIN_LINE_TICKS,
        false => &BRAIN_TICKS,
    };
    let mut diaries = Vec::new();
    for (prefix, at) in parts[..turns.len()].iter().zip(0..) {
        let paddr = Some(places.a_page + at * PAGE);
        diaries.push(b.frame(format!("{prefix}diary"), paddr, no_fill()));
    }

    let page = |frame, write| Extra {
        frame,
        write,
        cached: true,
    };
    // Each part's pages at the places the program looks for them.
    let placed = |pages: Vec<(u64, Extra)>| -> Result<Vec<Extra>, String> {
        let in_order = (0..).zip(&pages).all(|(at, (place, _))| at == *place);
        let pages = pages.into_iter().map(|(_, extra)| extra).collect();
        in_order
            .then_some(pages)
            .ok_or("a part's pages are not in their places".into())
    };
    let persons = |first: u64, write| {
        (first..)
            .zip(&person)
            .map(move |(place, &frame)| (place, page(frame, write)))
    };
    let clock_page = |write| Extra {
        frame: clock,
        write,
        cached: false,
    };
    let mut panel_pages = placed(vec![
        (abi::panel::ORDER, page(order, true)),
        (abi::panel::WHEEL, page(wheel, true)),
        (abi::panel::SHOWN, page(shown, false)),
        (abi::panel::CANVAS, page(canvas, false)),
        (abi::panel::DIARY, page(diaries[0], true)),
    ])?;
    let mut guard_pages = vec![
        (abi::guard::ORDER, page(order, false)),
        (abi::guard::ASK, page(ask, false)),
        // What comes down the line the guard puts there itself.
        (abi::guard::ANSWER, page(answer, on_a_line)),
        (abi::guard::SHOWN, page(shown, true)),
        (abi::guard::LOOK, page(look, true)),
        (abi::guard::SAID, page(said, true)),
        (abi::guard::DIARY, page(diaries[1], true)),
    ];
    guard_pages.extend(persons(abi::guard::PERSON, true));
    if let Some(frame) = watchdog {
        let device = Extra {
            frame,
            write: true,
            cached: false,
        };
        guard_pages.push((abi::guard::WATCHDOG, device));
    }
    let mut guard_pages = placed(guard_pages)?;
    let mut app_pages = vec![
        (abi::app::LOOK, page(look, false)),
        (abi::app::WHEEL, page(wheel, false)),
        (abi::app::ASK, page(ask, true)),
        (abi::app::CANVAS, page(canvas, true)),
        (abi::app::DIARY, page(diaries[2], true)),
    ];
    app_pages.extend(persons(abi::app::PERSON, false));
    let mut app_pages = placed(app_pages)?;
    // What is told in a4 is the last of a partition's.
    panel_pages.push(clock_page(false));
    guard_pages.push(clock_page(places.clock_written));
    if app == BrainApp::Reaches {
        app_pages.push(page(said, true));
    }

    let thread = |name, role, last: Option<usize>| Thread {
        name,
        role,
        priority: BRAIN_PRIORITY,
        caps: Vec::new(),
        fault_endpoint: 0,
        probe: 0,
        counter: 0,
        ipc_paddr: None,
        stack_paddr: None,
        page: Some(0),
        clock: last,
        stack: abi::BRAIN_STACK_PAGES,
    };
    let last = |pages: &[Extra]| Some(pages.len() - 1);
    let [panel_in, guard_in, app_in] = [0, 1, 2].map(|part: usize| turns[part].0);

    let role = match stands {
        true => abi::ROLE_PANEL_STANDS,
        false => abi::ROLE_PANEL,
    };
    let threads = vec![thread("main", role, last(&panel_pages))];
    let (_, uart_at, panel) = partition(
        &mut b,
        parts[0],
        image,
        threads,
        Some(uart),
        &panel_pages,
        panel_in,
    )?;
    let role = match (line, stands) {
        (Some(_), true) => abi::ROLE_LINE_GUARD_STANDS,
        (Some(_), false) => abi::ROLE_LINE_GUARD,
        (None, _) if holds == Holds::Watchdog => abi::ROLE_GUARD_WATCHED,
        (None, _) => abi::ROLE_GUARD,
    };
    let threads = vec![thread("main", role, last(&guard_pages))];
    let (_, line_at, guard) = partition(
        &mut b,
        parts[1],
        image,
        threads,
        line,
        &guard_pages,
        guard_in,
    )?;
    let threads = match app {
        BrainApp::Honest => vec![thread("main", abi::ROLE_APP, None)],
        BrainApp::Reaches => vec![thread("main", abi::ROLE_APP_TAKEN, last(&app_pages))],
        BrainApp::Taken => {
            let below = BRAIN_TAKEOVER.len() as u8;
            let tries = BRAIN_TAKEOVER
                .iter()
                .zip(0..)
                .map(|(&(name, role, at), i)| {
                    let (page, probe) = match at {
                        BrainTries::Look => (Some(0), 0),
                        BrainTries::Port => (None, uart_at),
                        BrainTries::Clock => (None, KERNEL_WINDOW + places.clock),
                        BrainTries::Nowhere => (None, 0),
                    };
                    Thread {
                        priority: BRAIN_PRIORITY - i,
                        page,
                        probe,
                        stack: STACK_PAGES,
                        ..thread(name, role, None)
                    }
                });
            let last = Thread {
                priority: BRAIN_PRIORITY - below,
                ..thread("main", abi::ROLE_APP_TAKEN, None)
            };
            tries.chain([last]).collect()
        }
    };
    let (_, _, app_at) = partition(&mut b, parts[2], image, threads, None, &app_pages, app_in)?;
    let mut every = vec![panel, guard, app_at];
    if let (Some(&diary), Some(&(table_in, _))) = (diaries.get(3), turns.get(3)) {
        let mut pages = vec![
            (abi::table::SAID, page(said, false)),
            (abi::table::ANSWER, page(answer, true)),
            (abi::table::DIARY, page(diary, true)),
        ];
        if let Some(frame) = pulses {
            let device = Extra {
                frame,
                write: true,
                cached: false,
            };
            pages.push((abi::table::PULSES, device));
        }
        let mut pages = placed(pages)?;
        pages.push(clock_page(false));
        let role = match pulses {
            Some(_) => abi::ROLE_TABLE_PULSES,
            None => abi::ROLE_TABLE,
        };
        let threads = vec![thread("main", role, last(&pages))];
        let (_, _, table) = partition(&mut b, parts[3], image, threads, None, &pages, table_in)?;
        every.push(table);
    }
    for (prefix, at) in parts.iter().zip(&every) {
        let apart = (0..)
            .zip(at)
            .all(|(i, &page)| page == at[0] + i * abi::CHANNEL_STRIDE);
        if !apart {
            return Err(format!(
                "{prefix}'s pages are at {at:#x?}, not {:#x} apart",
                abi::CHANNEL_STRIDE
            ));
        }
    }
    let attempts = BRAIN_TAKEOVER.iter().filter(|_| app == BrainApp::Taken);
    let attempts = attempts
        .map(|&(name, role, tries)| Attempt {
            tcb: format!("app_tcb_{name}"),
            role,
            at: match tries {
                BrainTries::Look => every[2][0],
                BrainTries::Port => uart_at,
                BrainTries::Clock => KERNEL_WINDOW + places.clock,
                BrainTries::Nowhere => 0,
            },
        })
        .collect();
    let (mut pages, mut clocks) = ([0; 4], [0; 4]);
    for (part, at) in every.iter().enumerate() {
        (pages[part], clocks[part]) = (at[0], at[at.len() - 1]);
    }
    // The app has none.
    clocks[2] = 0;
    let layout = BrainLayout {
        uart: uart_at,
        line: line_at,
        pages,
        clocks,
        attempts,
    };
    let mut spec = b.finish(sizes)?;
    schedule(&mut spec, turns);
    Ok((spec, layout))
}

/// The spec as `add-spec --spec-json` reads it.
pub fn to_json(spec: &InputSpec) -> String {
    serde_json::to_string_pretty(spec).unwrap()
}

#[cfg(test)]
mod tests;
