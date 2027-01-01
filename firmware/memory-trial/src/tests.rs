//! The numbers here are written out, and not taken from the code they hold: the pattern's by the
//! same sum done elsewhere, the boot ROM's from its datasheet. One thing is the code's own:
//! [`filled`] is made by [`fill`], whose first two words and last are held to written numbers.

use super::*;
use std::collections::HashSet;

/// All that is filled, as the chip would have it.
fn filled() -> Vec<u32> {
    let mut words = vec![0; 115_712];
    fill(&mut words, 0x2001_1000);
    words
}

#[test]
fn what_is_filled_is_the_memory_the_program_is_not_in() {
    // 520 kB of memory from 0x2000_0000, less 64 kB for the program and 4 kB for what it keeps.
    assert_eq!(
        FILLED,
        (0x2000_0000 + (64 + 4) * 1024, 0x2000_0000 + 520 * 1024)
    );
    assert_eq!(WORDS, 115_712);
    assert_eq!(WORDS * 4, 462_848);
}

#[test]
fn no_byte_of_the_pattern_is_zero_and_no_two_words_get_the_same() {
    assert_eq!(pattern(0x2001_1000), 0x114d_1101);
    assert_eq!(pattern(0x2001_1004), 0x8b29_f7c5);
    assert_eq!(pattern(0x2008_1ffc), 0x63e1_393d);
    let words = filled();
    assert_eq!(words[0], 0x114d_1101);
    assert_eq!(words[1], 0x8b29_f7c5);
    assert_eq!(words[115_711], 0x63e1_393d);
    let bytes = words.iter().flat_map(|word| word.to_le_bytes());
    assert_eq!(bytes.filter(|byte| *byte == 0).count(), 0);
    assert_eq!(words.iter().collect::<HashSet<_>>().len(), 115_712);
}

#[test]
fn only_a_word_that_is_as_it_was_filled_counts_as_kept() {
    // Four words written out: the first two as filled, one emptied, one with its neighbour's.
    let four = [0x114d_1101, 0x8b29_f7c5, 0, 0x8b29_f7c5];
    assert_eq!(kept(&four, 0x2001_1000), 2);
    let mut words = filled();
    assert_eq!(kept(&words, 0x2001_1000), 115_712);
    // Emptied, as the boot ROM is to leave it, and filled with ones.
    assert_eq!(kept(&vec![0; 115_712], 0x2001_1000), 0);
    assert_eq!(kept(&vec![u32::MAX; 115_712], 0x2001_1000), 0);
    // Each word a place further on than where it was filled.
    assert_eq!(kept(&words, 0x2001_1004), 0);
    assert_eq!(kept(&words[1..], 0x2001_1000), 0);
    // One word emptied, one with one bit other than it was, and one that holds its neighbour's.
    words[0] = 0;
    assert_eq!(kept(&words, 0x2001_1000), 115_711);
    words[115_711] ^= 1 << 31;
    assert_eq!(kept(&words, 0x2001_1000), 115_710);
    words[500] = words[501];
    assert_eq!(kept(&words, 0x2001_1000), 115_709);
    // The upper half emptied.
    words[57_856..].fill(0);
    assert_eq!(kept(&words, 0x2001_1000), 57_854);
    assert_eq!(kept(&[], 0x2001_1000), 0);
}

#[test]
fn the_boot_rom_is_told_what_its_datasheet_has() {
    // 5.2.4: "SCRATCH4: magic number 0xb007c0d3", "SCRATCH5: entry point XORed with magic
    // -0xb007c0d3 (0x4ff83f2d)", "SCRATCH6: stack pointer", "SCRATCH7: entry point". 5.2.4.1: the
    // entry 0xb007c0d3 is a kind of the boot ROM's own, "identified by the stack pointer value":
    // 2 the loader, 3 an image in memory, with "SCRATCH2: Parameter 0", "SCRATCH3: Parameter 1".
    let magic = 0xb007_c0d3_u32;
    let folded = magic ^ 0x4ff8_3f2d;
    assert_eq!(folded, 0xffff_fffe);
    // Where the program is looked for: the 64 kB from the start of the memory.
    let again = [0x2000_0000, 64 * 1024, magic, folded, 3, magic, 0xf111_ed00];
    assert_eq!(Then::Again.words(), again);
    // No switch of the loader's on, and all the words kept.
    let loader = [0, 0xa501_c400, magic, folded, 2, magic, 0];
    assert_eq!(Then::Loader { kept: 115_712 }.words(), loader);
}

#[test]
fn the_count_is_told_apart_from_what_two_other_starts_leave() {
    let told = |kept| Then::Loader { kept }.words()[1];
    for kept in [0, 1, 57_856, 115_711, 115_712] {
        assert_eq!(told(kept) >> 24, 0xa5, "{kept}");
        assert_eq!(told(kept) & 0x00ff_ffff, kept, "{kept}");
    }
    // None kept is not the zero that a start with the power just on leaves there. And a count of
    // 65,536 is not the 0x0001_0000 that a start into memory leaves there.
    assert_eq!(told(0), 0xa500_0000);
    assert_eq!(told(64 * 1024), 0xa501_0000);
    // The start that counts takes away the word that says the memory was filled.
    assert_eq!(Then::Loader { kept: 0 }.words()[6], 0);
}
