//! What a frame is, and what is proved of it. For Verus alone: no other compiler sees this file.
//! It is what the proof is read against, so it is in the trusted base (`trusted-base.toml`,
//! `dock-layout`), and the lemmas that Verus checks are not here but in `lemmas.rs`.
//!
//! First, what a message is taken to be: a [`MessageV`] is a `Message` with each list as the
//! things in it ([`message_view`]). Then the layout, forwards, with no word of the reader in it:
//! the byte that says which message, its fields one after another as `SHAPE` lists them
//! (`lib.rs`), each number with its low byte first, and the CRC-32C of all of that. The CRC is
//! written out here a bit at a time (RFC 3720, section 12.1: the polynomial 0x11edc6f41, the
//! register all ones before and turned over after, here with its bits the other way round, so
//! 0x82f63b78). That it is that CRC is not proved. The tests hold the code to the RFC's own five
//! examples, and the code is proved to be this.
//!
//! Last, the statements. [`a_frame_is_read_as_the_message_it_is`] is the theorem: the reader's
//! specification, `s_read` (`spec.rs`), gives a message for a frame exactly when the message can
//! be written ([`wf`]) and the frame is that message's. So no two messages have one frame
//! ([`a_frame_is_one_message_s`]), and no frame is longer than the line's framing allows
//! ([`a_frame_fits_the_line`]). The reader itself is proved, beside its code, to return what
//! `s_read` gives (`reader.rs`).

use crate::lemmas::*;
use crate::spec::*;
use crate::*;
use vstd::prelude::*;

verus! {

/// A message, with each of its lists as the things in it.
pub enum MessageV {
    Who { brain: u32 },
    How { head: Head },
    Hello { kind: u16, serial: u32, brain: u32, machine: u32, longest: u16, things: Seq<Thing> },
    Start { head: Head, hold: u16 },
    Target { head: Head, hold: u16, aims: Seq<Aim> },
    Stop { head: Head },
    Status { head: Head, said: Said, readings: Seq<i32> },
}

/// A list of things, as the contracts take it: the first `count` of its places.
pub open(crate) spec fn things_view(l: Things) -> Seq<Thing> {
    l.all@.subrange(0, l.count as int)
}

/// A list of aims, as the contracts take it: the first `count` of its places.
pub open(crate) spec fn aims_view(l: Aims) -> Seq<Aim> {
    l.all@.subrange(0, l.count as int)
}

/// A list of readings, as the contracts take it: the first `count` of its places.
pub open(crate) spec fn readings_view(l: Readings) -> Seq<i32> {
    l.all@.subrange(0, l.count as int)
}

/// A message, as the contracts take it: each field by its name, each list as the things in it.
pub open spec fn message_view(m: Message) -> MessageV {
    match m {
        Message::Who { brain } => MessageV::Who { brain },
        Message::How { head } => MessageV::How { head },
        Message::Hello { kind, serial, brain, machine, longest, things } =>
            MessageV::Hello { kind, serial, brain, machine, longest, things: things_view(things) },
        Message::Start { head, hold } => MessageV::Start { head, hold },
        Message::Target { head, hold, aims } => MessageV::Target { head, hold, aims: aims_view(aims) },
        Message::Stop { head } => MessageV::Stop { head },
        Message::Status { head, said, readings } =>
            MessageV::Status { head, said, readings: readings_view(readings) },
    }
}

/// A number as two bytes, the low byte first.
pub open spec fn e16(v: u16) -> Seq<u8> {
    seq![(v & 0xff) as u8, ((v >> 8) & 0xff) as u8]
}

/// A number as four bytes, the low byte first.
pub open spec fn e32(v: u32) -> Seq<u8> {
    seq![
        (v & 0xff) as u8,
        ((v >> 8) & 0xff) as u8,
        ((v >> 16) & 0xff) as u8,
        ((v >> 24) & 0xff) as u8,
    ]
}

/// A number's two's complement.
pub open spec fn complement(v: i32) -> u32 {
    if v >= 0 {
        v as u32
    } else {
        (v + 0x1_0000_0000) as u32
    }
}

// A field, and then `rest`: a message is its fields one after another.

#[verifier::opaque]
pub open spec fn p8(v: u8, rest: Seq<u8>) -> Seq<u8> {
    seq![v] + rest
}

#[verifier::opaque]
pub open spec fn p16(v: u16, rest: Seq<u8>) -> Seq<u8> {
    e16(v) + rest
}

#[verifier::opaque]
pub open spec fn p32(v: u32, rest: Seq<u8>) -> Seq<u8> {
    e32(v) + rest
}

/// A number that may be below zero.
pub open spec fn pi32(v: i32, rest: Seq<u8>) -> Seq<u8> {
    p32(complement(v), rest)
}

/// No or yes.
pub open spec fn p_bool(v: bool, rest: Seq<u8>) -> Seq<u8> {
    p8(if v { 1 } else { 0 }, rest)
}

pub open spec fn p_does(v: Does, rest: Seq<u8>) -> Seq<u8> {
    p8(
        match v {
            Does::Move => 1,
            Does::Switch => 2,
            Does::Sense => 3,
        },
        rest,
    )
}

pub open spec fn p_unit(v: Unit, rest: Seq<u8>) -> Seq<u8> {
    p8(
        match v {
            Unit::One => 0,
            Unit::Micrometre => 1,
            Unit::Millidegree => 2,
            Unit::Millivolt => 3,
            Unit::Milliamp => 4,
            Unit::MilliCelsius => 5,
            Unit::Pascal => 6,
            Unit::Thousandth => 7,
            Unit::Millinewton => 8,
        },
        rest,
    )
}

pub open spec fn p_answer(v: Answer, rest: Seq<u8>) -> Seq<u8> {
    p8(
        match v {
            Answer::Obeyed => 0,
            Answer::Machine => 1,
            Answer::Talk => 2,
            Answer::Count => 3,
            Answer::Run => 4,
            Answer::Held => 5,
            Answer::Limits => 6,
        },
        rest,
    )
}

pub open spec fn p_ended(v: Ended, rest: Seq<u8>) -> Seq<u8> {
    p8(
        match v {
            Ended::None => 0,
            Ended::Stop => 1,
            Ended::RanOut => 2,
            Ended::Button => 3,
            Ended::Wire => 4,
            Ended::Fault => 5,
            Ended::Asked => 6,
            Ended::Clock => 7,
        },
        rest,
    )
}

#[verifier::opaque]
pub open spec fn p_head(h: Head, rest: Seq<u8>) -> Seq<u8> {
    p32(h.brain, p32(h.machine, p16(h.kind, p32(h.serial, p32(h.count, rest)))))
}

#[verifier::opaque]
pub open spec fn p_said(v: Said, rest: Seq<u8>) -> Seq<u8> {
    p_answer(v.answer, p_bool(v.run, p_bool(v.still, p_ended(v.ended, p16(v.fault, rest)))))
}

#[verifier::opaque]
pub open spec fn p_thing(t: Thing, rest: Seq<u8>) -> Seq<u8> {
    p_does(t.does, p_unit(t.unit, pi32(t.low, pi32(t.high, p32(t.fastest, rest)))))
}

#[verifier::opaque]
pub open spec fn p_aim(a: Aim, rest: Seq<u8>) -> Seq<u8> {
    pi32(a.to, p32(a.fastest, rest))
}

/// Things one after another, and then `rest`.
pub open spec fn p_each_thing(l: Seq<Thing>, rest: Seq<u8>) -> Seq<u8>
    decreases l.len(),
{
    if l.len() == 0 {
        rest
    } else {
        p_thing(l[0], p_each_thing(l.drop_first(), rest))
    }
}

/// Aims one after another, and then `rest`.
pub open spec fn p_each_aim(l: Seq<Aim>, rest: Seq<u8>) -> Seq<u8>
    decreases l.len(),
{
    if l.len() == 0 {
        rest
    } else {
        p_aim(l[0], p_each_aim(l.drop_first(), rest))
    }
}

/// Readings one after another, and then `rest`.
pub open spec fn p_each_reading(l: Seq<i32>, rest: Seq<u8>) -> Seq<u8>
    decreases l.len(),
{
    if l.len() == 0 {
        rest
    } else {
        pi32(l[0], p_each_reading(l.drop_first(), rest))
    }
}

/// A list of things: how many, and then each.
#[verifier::opaque]
pub open spec fn p_things(l: Seq<Thing>, rest: Seq<u8>) -> Seq<u8> {
    p8(l.len() as u8, p_each_thing(l, rest))
}

/// A list of aims: how many, and then each.
#[verifier::opaque]
pub open spec fn p_aims(l: Seq<Aim>, rest: Seq<u8>) -> Seq<u8> {
    p8(l.len() as u8, p_each_aim(l, rest))
}

/// A list of readings: how many, and then each.
#[verifier::opaque]
pub open spec fn p_readings(l: Seq<i32>, rest: Seq<u8>) -> Seq<u8> {
    p8(l.len() as u8, p_each_reading(l, rest))
}

/// A message that can be written: each list has sixty-four at the most.
pub open spec fn wf(m: MessageV) -> bool {
    match m {
        MessageV::Hello { things, .. } => things.len() <= 64,
        MessageV::Target { aims, .. } => aims.len() <= 64,
        MessageV::Status { readings, .. } => readings.len() <= 64,
        _ => true,
    }
}

/// The byte a message's frame begins with.
pub open spec fn code_of(m: MessageV) -> u8 {
    match m {
        MessageV::Who { .. } => 1,
        MessageV::How { .. } => 2,
        MessageV::Hello { .. } => 3,
        MessageV::Start { .. } => 4,
        MessageV::Target { .. } => 5,
        MessageV::Stop { .. } => 6,
        MessageV::Status { .. } => 7,
    }
}

/// A message's fields, one after another as `SHAPE` lists them, and then `rest`.
pub open spec fn p_fields(m: MessageV, rest: Seq<u8>) -> Seq<u8> {
    match m {
        MessageV::Who { brain } => p32(brain, rest),
        MessageV::How { head } => p_head(head, rest),
        MessageV::Hello { kind, serial, brain, machine, longest, things } => p32(
            VERSION,
            p16(kind, p32(serial, p32(brain, p32(machine, p16(longest, p_things(things, rest)))))),
        ),
        MessageV::Start { head, hold } => p_head(head, p16(hold, rest)),
        MessageV::Target { head, hold, aims } => p_head(head, p16(hold, p_aims(aims, rest))),
        MessageV::Stop { head } => p_head(head, rest),
        MessageV::Status { head, said, readings } => p_head(
            head,
            p_said(said, p_readings(readings, rest)),
        ),
    }
}

/// The CRC's register after one bit.
pub open spec fn crc_shift(register: u32) -> u32 {
    if register & 1 == 1 {
        (register >> 1) ^ 0x82f6_3b78
    } else {
        register >> 1
    }
}

/// The CRC's register after one byte.
pub open spec fn crc_byte(register: u32, b: u8) -> u32 {
    let r = register ^ (b as u32);
    crc_shift(crc_shift(crc_shift(crc_shift(crc_shift(crc_shift(crc_shift(crc_shift(r))))))))
}

/// The CRC's register after some bytes, one after another.
pub open spec fn crc_of(register: u32, s: Seq<u8>) -> u32
    decreases s.len(),
{
    if s.len() == 0 {
        register
    } else {
        crc_byte(crc_of(register, s.drop_last()), s.last())
    }
}

/// The CRC-32C of some bytes.
pub open spec fn check_of(s: Seq<u8>) -> u32 {
    crc_of(0xffff_ffff, s) ^ 0xffff_ffff
}

/// A message's bytes before its check value: the byte that says which it is, and its fields.
pub open spec fn body(m: MessageV) -> Seq<u8> {
    p8(code_of(m), p_fields(m, Seq::<u8>::empty()))
}

/// The frame a message is: its bytes, and their check value.
pub open spec fn frame(m: MessageV) -> Seq<u8> {
    body(m) + e32(check_of(body(m)))
}

/// The theorem. The reader's specification reads a message from a frame exactly when the message
/// can be written and the frame is that message's. So a frame that is no message's is refused,
/// and no two messages have one frame.
pub proof fn a_frame_is_read_as_the_message_it_is(f: Seq<u8>, m: MessageV)
    ensures
        s_read(f) == Ok::<MessageV, Refused>(m) <==> (wf(m) && f == frame(m)),
{
    what_is_read_is_the_frame_s_message(f);
    if wf(m) {
        a_frame_is_read_as_its_message(m);
    }
}

/// No two messages have one frame.
pub proof fn a_frame_is_one_message_s(m: MessageV, other: MessageV)
    requires
        wf(m),
        wf(other),
        frame(m) == frame(other),
    ensures
        m == other,
{
    a_frame_is_read_as_the_message_it_is(frame(m), m);
    a_frame_is_read_as_the_message_it_is(frame(m), other);
}

/// No message that can be written has a frame past 922 bytes, so each fits in [`FRAME`], the longest
/// the line's framing takes (`line.rs`).
pub proof fn a_frame_fits_the_line(m: MessageV)
    requires
        wf(m),
    ensures
        frame(m).len() <= 922 <= FRAME,
{
    how_long_a_body_is(m);
}

} // verus!
