//! What the reader's contracts are written in: a second reader, as functions of a frame's bytes,
//! which Verus holds the code to line by line (`reader.rs`). For Verus alone: no other compiler
//! sees this file. Nothing here is in the trusted base: the theorem in `layout.rs` is that
//! `s_read` is the layout there and nothing else, so a mistake here that the code shares would
//! fail that proof.

use crate::layout::*;
use crate::*;
use vstd::prelude::*;

verus! {

/// Two bytes as a number, the low byte first.
pub open spec fn le16(s: Seq<u8>) -> u16 {
    (s[0] as u16) | ((s[1] as u16) << 8)
}

/// Four bytes as a number, the low byte first.
pub open spec fn le32(s: Seq<u8>) -> u32 {
    (s[0] as u32) | ((s[1] as u32) << 8) | ((s[2] as u32) << 16) | ((s[3] as u32) << 24)
}

/// The first `n` bytes and what is left.
pub open spec fn s_bytes(s: Seq<u8>, n: int) -> Result<(Seq<u8>, Seq<u8>), Refused> {
    if s.len() < n {
        Err(Refused::Short)
    } else {
        Ok((s.subrange(0, n), s.subrange(n, s.len() as int)))
    }
}

pub open spec fn s_u8(s: Seq<u8>) -> Result<(u8, Seq<u8>), Refused> {
    if s.len() < 1 {
        Err(Refused::Short)
    } else {
        Ok((s[0], s.subrange(1, s.len() as int)))
    }
}

pub open spec fn s_u16(s: Seq<u8>) -> Result<(u16, Seq<u8>), Refused> {
    if s.len() < 2 {
        Err(Refused::Short)
    } else {
        Ok((le16(s), s.subrange(2, s.len() as int)))
    }
}

pub open spec fn s_u32(s: Seq<u8>) -> Result<(u32, Seq<u8>), Refused> {
    if s.len() < 4 {
        Err(Refused::Short)
    } else {
        Ok((le32(s), s.subrange(4, s.len() as int)))
    }
}

/// One field and then the rest: what `?` is in the reader.
pub open spec fn then<A, B>(
    r: Result<(A, Seq<u8>), Refused>,
    f: spec_fn(A, Seq<u8>) -> Result<(B, Seq<u8>), Refused>,
) -> Result<(B, Seq<u8>), Refused> {
    match r {
        Ok((a, rest)) => f(a, rest),
        Err(e) => Err(e),
    }
}

/// The number whose two's complement `v` is.
pub open spec fn signed(v: u32) -> i32 {
    if v < 0x8000_0000 {
        v as i32
    } else {
        (v - 0x1_0000_0000) as i32
    }
}

pub open spec fn s_i32(s: Seq<u8>) -> Result<(i32, Seq<u8>), Refused> {
    then(s_u32(s), |v: u32, s: Seq<u8>| Ok((signed(v), s)))
}

pub open spec fn s_bool(s: Seq<u8>) -> Result<(bool, Seq<u8>), Refused> {
    then(s_u8(s), |b: u8, s: Seq<u8>|
        match b {
            0 => Ok((false, s)),
            1 => Ok((true, s)),
            _ => Err(Refused::Word),
        })
}

pub open spec fn s_does(s: Seq<u8>) -> Result<(Does, Seq<u8>), Refused> {
    then(s_u8(s), |b: u8, s: Seq<u8>|
        match b {
            1 => Ok((Does::Move, s)),
            2 => Ok((Does::Switch, s)),
            3 => Ok((Does::Sense, s)),
            _ => Err(Refused::Word),
        })
}

pub open spec fn s_unit(s: Seq<u8>) -> Result<(Unit, Seq<u8>), Refused> {
    then(s_u8(s), |b: u8, s: Seq<u8>|
        match b {
            0 => Ok((Unit::One, s)),
            1 => Ok((Unit::Micrometre, s)),
            2 => Ok((Unit::Millidegree, s)),
            3 => Ok((Unit::Millivolt, s)),
            4 => Ok((Unit::Milliamp, s)),
            5 => Ok((Unit::MilliCelsius, s)),
            6 => Ok((Unit::Pascal, s)),
            7 => Ok((Unit::Thousandth, s)),
            8 => Ok((Unit::Millinewton, s)),
            _ => Err(Refused::Word),
        })
}

pub open spec fn s_answer(s: Seq<u8>) -> Result<(Answer, Seq<u8>), Refused> {
    then(s_u8(s), |b: u8, s: Seq<u8>|
        match b {
            0 => Ok((Answer::Obeyed, s)),
            1 => Ok((Answer::Machine, s)),
            2 => Ok((Answer::Talk, s)),
            3 => Ok((Answer::Count, s)),
            4 => Ok((Answer::Run, s)),
            5 => Ok((Answer::Held, s)),
            6 => Ok((Answer::Limits, s)),
            _ => Err(Refused::Word),
        })
}

pub open spec fn s_ended(s: Seq<u8>) -> Result<(Ended, Seq<u8>), Refused> {
    then(s_u8(s), |b: u8, s: Seq<u8>|
        match b {
            0 => Ok((Ended::None, s)),
            1 => Ok((Ended::Stop, s)),
            2 => Ok((Ended::RanOut, s)),
            3 => Ok((Ended::Button, s)),
            4 => Ok((Ended::Wire, s)),
            5 => Ok((Ended::Fault, s)),
            6 => Ok((Ended::Asked, s)),
            7 => Ok((Ended::Clock, s)),
            _ => Err(Refused::Word),
        })
}

pub open spec fn s_head(s: Seq<u8>) -> Result<(Head, Seq<u8>), Refused> {
    then(s_u32(s), |brain: u32, s: Seq<u8>|
        then(s_u32(s), |machine: u32, s: Seq<u8>|
            then(s_u16(s), |kind: u16, s: Seq<u8>|
                then(s_u32(s), |serial: u32, s: Seq<u8>|
                    then(s_u32(s), |count: u32, s: Seq<u8>|
                        Ok((Head { brain, machine, kind, serial, count }, s)))))))
}

pub open spec fn s_said(s: Seq<u8>) -> Result<(Said, Seq<u8>), Refused> {
    then(s_answer(s), |answer: Answer, s: Seq<u8>|
        then(s_bool(s), |run: bool, s: Seq<u8>|
            then(s_bool(s), |still: bool, s: Seq<u8>|
                then(s_ended(s), |ended: Ended, s: Seq<u8>|
                    then(s_u16(s), |fault: u16, s: Seq<u8>|
                        Ok((Said { answer, run, still, ended, fault }, s)))))))
}

pub open spec fn s_thing(s: Seq<u8>) -> Result<(Thing, Seq<u8>), Refused> {
    then(s_does(s), |does: Does, s: Seq<u8>|
        then(s_unit(s), |unit: Unit, s: Seq<u8>|
            then(s_i32(s), |low: i32, s: Seq<u8>|
                then(s_i32(s), |high: i32, s: Seq<u8>|
                    then(s_u32(s), |fastest: u32, s: Seq<u8>|
                        Ok((Thing { does, unit, low, high, fastest }, s)))))))
}

pub open spec fn s_aim(s: Seq<u8>) -> Result<(Aim, Seq<u8>), Refused> {
    then(s_i32(s), |to: i32, s: Seq<u8>|
        then(s_u32(s), |fastest: u32, s: Seq<u8>| Ok((Aim { to, fastest }, s))))
}

/// One of a list, and then the rest of the list.
pub open spec fn and_more<A>(
    first: A,
    more: Result<(Seq<A>, Seq<u8>), Refused>,
) -> Result<(Seq<A>, Seq<u8>), Refused> {
    match more {
        Ok((l, rest)) => Ok((seq![first] + l, rest)),
        Err(e) => Err(e),
    }
}

/// `n` things.
pub open spec fn s_each_thing(n: nat, s: Seq<u8>) -> Result<(Seq<Thing>, Seq<u8>), Refused>
    decreases n,
{
    if n == 0 {
        Ok((Seq::<Thing>::empty(), s))
    } else {
        match s_thing(s) {
            Ok((first, rest)) => and_more(first, s_each_thing((n - 1) as nat, rest)),
            Err(e) => Err(e),
        }
    }
}

/// `n` aims.
pub open spec fn s_each_aim(n: nat, s: Seq<u8>) -> Result<(Seq<Aim>, Seq<u8>), Refused>
    decreases n,
{
    if n == 0 {
        Ok((Seq::<Aim>::empty(), s))
    } else {
        match s_aim(s) {
            Ok((first, rest)) => and_more(first, s_each_aim((n - 1) as nat, rest)),
            Err(e) => Err(e),
        }
    }
}

/// `n` readings.
pub open spec fn s_each_reading(n: nat, s: Seq<u8>) -> Result<(Seq<i32>, Seq<u8>), Refused>
    decreases n,
{
    if n == 0 {
        Ok((Seq::<i32>::empty(), s))
    } else {
        match s_i32(s) {
            Ok((first, rest)) => and_more(first, s_each_reading((n - 1) as nat, rest)),
            Err(e) => Err(e),
        }
    }
}

pub open spec fn s_things(s: Seq<u8>) -> Result<(Seq<Thing>, Seq<u8>), Refused> {
    then(s_u8(s), |n: u8, s: Seq<u8>|
        if n > 64 {
            Err(Refused::Many)
        } else {
            s_each_thing(n as nat, s)
        })
}

pub open spec fn s_aims(s: Seq<u8>) -> Result<(Seq<Aim>, Seq<u8>), Refused> {
    then(s_u8(s), |n: u8, s: Seq<u8>|
        if n > 64 {
            Err(Refused::Many)
        } else {
            s_each_aim(n as nat, s)
        })
}

pub open spec fn s_readings(s: Seq<u8>) -> Result<(Seq<i32>, Seq<u8>), Refused> {
    then(s_u8(s), |n: u8, s: Seq<u8>|
        if n > 64 {
            Err(Refused::Many)
        } else {
            s_each_reading(n as nat, s)
        })
}

pub open spec fn s_hello(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |version: u32, s: Seq<u8>|
        if version != VERSION {
            Err(Refused::Version)
        } else {
            then(s_u16(s), |kind: u16, s: Seq<u8>|
                then(s_u32(s), |serial: u32, s: Seq<u8>|
                    then(s_u32(s), |brain: u32, s: Seq<u8>|
                        then(s_u32(s), |machine: u32, s: Seq<u8>|
                            then(s_u16(s), |longest: u16, s: Seq<u8>|
                                then(s_things(s), |things: Seq<Thing>, s: Seq<u8>|
                                    Ok((MessageV::Hello { kind, serial, brain, machine, longest, things }, s))))))))
        })
}

/// The fields of the message that begins with `code`.
pub open spec fn s_fields(code: u8, s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    match code {
        1 => then(s_u32(s), |brain: u32, s: Seq<u8>| Ok((MessageV::Who { brain }, s))),
        2 => then(s_head(s), |head: Head, s: Seq<u8>| Ok((MessageV::How { head }, s))),
        3 => s_hello(s),
        4 => then(s_head(s), |head: Head, s: Seq<u8>|
            then(s_u16(s), |hold: u16, s: Seq<u8>| Ok((MessageV::Start { head, hold }, s)))),
        5 => then(s_head(s), |head: Head, s: Seq<u8>|
            then(s_u16(s), |hold: u16, s: Seq<u8>|
                then(s_aims(s), |aims: Seq<Aim>, s: Seq<u8>|
                    Ok((MessageV::Target { head, hold, aims }, s))))),
        6 => then(s_head(s), |head: Head, s: Seq<u8>| Ok((MessageV::Stop { head }, s))),
        7 => then(s_head(s), |head: Head, s: Seq<u8>|
            then(s_said(s), |said: Said, s: Seq<u8>|
                then(s_readings(s), |readings: Seq<i32>, s: Seq<u8>|
                    Ok((MessageV::Status { head, said, readings }, s))))),
        _ => Err(Refused::Kind),
    }
}

/// The CRC's register after some bytes, by halves, as the code takes them.
pub open spec fn s_crc(register: u32, s: Seq<u8>) -> u32
    decreases s.len(),
{
    if s.len() == 0 {
        register
    } else if s.len() == 1 {
        crc_byte(register, s[0])
    } else {
        let half = s.len() / 2;
        s_crc(
            s_crc(register, s.subrange(0, half as int)),
            s.subrange(half as int, s.len() as int),
        )
    }
}

pub open spec fn s_check(s: Seq<u8>) -> u32 {
    s_crc(0xffff_ffff, s) ^ 0xffff_ffff
}

/// A frame's bytes before its check value, when that is theirs.
pub open spec fn s_checked(f: Seq<u8>) -> Result<Seq<u8>, Refused> {
    if f.len() < 4 {
        Err(Refused::Short)
    } else {
        let body = f.subrange(0, f.len() - 4);
        if le32(f.subrange(f.len() - 4, f.len() as int)) == s_check(body) {
            Ok(body)
        } else {
            Err(Refused::Damaged)
        }
    }
}

/// The message a frame is.
pub open spec fn s_read(f: Seq<u8>) -> Result<MessageV, Refused> {
    match s_checked(f) {
        Ok(body) => match s_u8(body) {
            Ok((code, s)) => match s_fields(code, s) {
                Ok((message, rest)) => if rest.len() == 0 {
                    Ok(message)
                } else {
                    Err(Refused::Long)
                },
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    }
}

} // verus!
