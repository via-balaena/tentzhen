//! The image the board's U-Boot starts: rust-sel4's loader, with seL4 and the initializer inside
//! it, as the bytes memory is to hold ([`flatten`]), behind the 64-byte header `bootm` reads
//! ([`uimage`]).
//!
//! `bootm` with a legacy image checks its two checksums, copies what follows the header to the
//! address the header names, and jumps to its entry point with the number of the hart it runs on
//! in `a0` and the device tree's address in `a1` (`bootm_load_os`, `common/bootm.c`;
//! `boot_jump_linux`, `arch/riscv/lib/bootm.c`), which is what the loader's `_start` takes. It does
//! so for an image that says it holds a Linux kernel, as Microkit's image for the Star64 does too
//! (`uimage.rs`, seL4/microkit at eb16d479). U-Boot's files here are StarFive's, starfive-tech/u-boot
//! at c4c67bb6 of 2025-09-15, read 2026-12-25: the firmware on the board was built on 2023-02-12,
//! from a commit it doesn't name. The board's U-Boot started such an image on 2026-12-25
//! (`lab/records/2026-12-25-vf2-step0-boots.toml`), and so did U-Boot v2026.10
//! (`lab/records/2026-12-25-vf2-newer-firmware.toml`).

use std::ops::Range;

use tentzhen_system::{Image, Segment};

use crate::Result;

/// The longest image: the vendor's `bootm` refuses one past 64 MiB (`CONFIG_SYS_BOOTM_LEN`,
/// `include/configs/starfive-visionfive2.h`).
pub const LONGEST: u64 = 64 << 20;

/// A program as the bytes memory is to hold, all of its segments and the zeros between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flat {
    /// The lowest address it is linked at.
    pub load: u64,
    pub entry: u64,
    pub bytes: Vec<u8>,
}

impl Flat {
    /// The addresses it takes up.
    pub fn range(&self) -> Range<u64> {
        self.load..self.load + self.bytes.len() as u64
    }
}

/// The program `image`, read from the file `elf`, as the bytes memory is to hold: each segment at
/// the address it is linked at, which on this loader, run with no page tables, is where it is to
/// be, and zeros where no segment's file has bytes. Refuses one with nothing to load, segments one
/// over another, a segment with more in the file than in memory or past the file's end, one longer
/// than [`LONGEST`], and an entry point in no executable segment's bytes.
pub fn flatten(image: &Image, elf: &[u8]) -> Result<Flat> {
    let file = &image.file;
    let mut segments: Vec<&Segment> = image.segments.iter().filter(|s| s.mem_size > 0).collect();
    segments.sort_by_key(|s| s.vaddr);
    let load = segments
        .first()
        .ok_or(format!("{file}: nothing to load"))?
        .vaddr;
    let mut bytes: Vec<u8> = Vec::new();
    for s in &segments {
        let at = s.vaddr - load;
        if at < bytes.len() as u64 {
            return Err(format!("{file}: two segments at {:#x}", s.vaddr));
        }
        let end = at
            .checked_add(s.mem_size)
            .filter(|&end| end <= LONGEST)
            .ok_or(format!("{file}: longer than {LONGEST:#x} bytes"))?;
        let from_file = s
            .offset
            .checked_add(s.file_size)
            .filter(|_| s.file_size <= s.mem_size)
            .and_then(|to| elf.get(usize::try_from(s.offset).ok()?..usize::try_from(to).ok()?))
            .ok_or(format!(
                "{file}: the segment at {:#x} has {:#x} bytes in the file at {:#x}, and {:#x} in memory",
                s.vaddr, s.file_size, s.offset, s.mem_size
            ))?;
        bytes.resize(at as usize, 0);
        bytes.extend(from_file);
        bytes.resize(end as usize, 0);
    }
    let entered =
        |s: &&Segment| s.execute && (s.vaddr..s.vaddr + s.file_size).contains(&image.entry);
    if !segments.iter().any(entered) {
        return Err(format!(
            "{file}: enters at {:#x}, where it has no code",
            image.entry
        ));
    }
    Ok(Flat {
        load,
        entry: image.entry,
        bytes,
    })
}

/// The header's length.
pub const HEADER: usize = 64;
/// The header's first four bytes, and the four codes it gives (`include/image.h`).
const IH_MAGIC: u32 = 0x2705_1956;
const IH_OS_LINUX: u8 = 5;
const IH_ARCH_RISCV: u8 = 26;
const IH_TYPE_KERNEL: u8 = 2;
const IH_COMP_NONE: u8 = 0;
/// The longest name the header has room for.
const NAME: usize = 32;

/// `flat` behind the header U-Boot's `bootm` and `iminfo` read (`image_header_t`,
/// `include/image.h`), its numbers most significant byte first, named `name`. The time it gives is
/// 0, so the same program always makes the same file. Refuses an address or a length the header's
/// 32 bits don't hold, and a name longer than its 32 bytes.
pub fn uimage(flat: &Flat, name: &str) -> Result<Vec<u8>> {
    let field = |what: &str, n: u64| {
        u32::try_from(n).map_err(|_| format!("{name}: its {what}, {n:#x}, is past 32 bits"))
    };
    if name.len() > NAME {
        return Err(format!("{name}: a name longer than {NAME} bytes"));
    }
    let mut out = Vec::with_capacity(HEADER + flat.bytes.len());
    for word in [
        IH_MAGIC,
        0, // The header's checksum, taken with this field 0 (`image_check_hcrc`, `common/image.c`).
        0, // The time.
        field("length", flat.bytes.len() as u64)?,
        field("load address", flat.load)?,
        field("entry point", flat.entry)?,
        crc32(&flat.bytes),
    ] {
        out.extend(word.to_be_bytes());
    }
    out.extend([IH_OS_LINUX, IH_ARCH_RISCV, IH_TYPE_KERNEL, IH_COMP_NONE]);
    out.extend(name.as_bytes());
    out.resize(HEADER, 0);
    let header = crc32(&out);
    out[4..8].copy_from_slice(&header.to_be_bytes());
    out.extend(&flat.bytes);
    Ok(out)
}

/// Refuses a file that isn't a whole image: a header of [`uimage`]'s, by its first four bytes
/// and its checksum, and after it as many bytes as it says, by theirs. A file cut short says it
/// is longer than it is; and one of no bytes has a CRC-32, 0, which U-Boot gives for no bytes
/// too.
pub fn whole(file: &[u8]) -> Result<()> {
    let (header, bytes) = file
        .split_at_checked(HEADER)
        .ok_or(format!("{} bytes, which is no image", file.len()))?;
    let word = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().unwrap());
    let mut unsigned = header.to_vec();
    unsigned[4..8].fill(0);
    if word(0) != IH_MAGIC || word(4) != crc32(&unsigned) {
        return Err("it doesn't begin with an image's header".into());
    }
    if u64::from(word(12)) != bytes.len() as u64 {
        return Err(format!(
            "its header says {:#x} bytes follow it, and {:#x} do",
            word(12),
            bytes.len()
        ));
    }
    if word(24) != crc32(bytes) {
        return Err("its bytes are not the ones its header was made for".into());
    }
    Ok(())
}

/// The CRC-32 of zlib and Ethernet, which U-Boot's `crc32` is: polynomial 0x04c11db7, its bits
/// reversed, from all ones and inverted at the end.
pub fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| {
            (c >> 1) ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// Where the image is put before `bootm` copies it into place: the board's U-Boot's own `loadaddr`
/// (`lab/log/2026-12-25.jsonl`, entry 32).
pub const PUT_AT: u64 = 0xa000_0000;
/// Where the device tree `bootm` hands on is put, its `fdt_addr_r` (the same entry), and room for
/// one.
pub const DEVICE_TREE: Range<u64> = 0x4600_0000..0x4610_0000;
/// What is left to U-Boot while it runs: it has moved itself to 0xfff45000 (`relocaddr`, the same
/// entry), just under 4 GiB, with its heap and its stack below. How far down those go was not
/// measured; this leaves them 255 MiB.
pub const U_BOOT: Range<u64> = 0xf000_0000..0x1_0000_0000;

/// Checks where U-Boot is to put the image, before and after `bootm` copies it into place: both in
/// `memory`, the RAM the kernel's build names, which leaves out OpenSBI's 2 MiB below the kernel;
/// and neither over the other, over the device tree, or over U-Boot, which is still running.
pub fn check_place(flat: &Flat, memory: &[Range<u64>]) -> Result<()> {
    let put = PUT_AT..PUT_AT + (HEADER + flat.bytes.len()) as u64;
    let own = [("in place", flat.range()), ("as put there", put)];
    for (what, r) in &own {
        if !memory.iter().any(|m| m.start <= r.start && r.end <= m.end) {
            return Err(format!(
                "the image {what}, {:#x}..{:#x}, is outside the kernel's RAM",
                r.start, r.end
            ));
        }
    }
    let others = [
        own[1].clone(),
        ("the device tree", DEVICE_TREE),
        ("U-Boot", U_BOOT),
    ];
    for (i, (what, r)) in own.iter().enumerate() {
        for (other, o) in &others[i..] {
            if r.start < o.end && o.start < r.end {
                return Err(format!(
                    "the image {what}, {:#x}..{:#x}, is over {}, {:#x}..{:#x}",
                    r.start,
                    r.end,
                    match *other {
                        "as put there" => "the image as put there",
                        other => other,
                    },
                    o.start,
                    o.end
                ));
            }
        }
    }
    Ok(())
}
