//! The reader of a frame: its check value, its message's fields, and the cursor under them. This
//! is the code Verus proves. Every function here carries a contract, which is an attribute that
//! only Verus sees, and returns what the contract says: what the contracts are written in is in
//! `spec.rs`, and what they come to in `layout.rs`. A test holds this file to have no function
//! without one (`crates/repo`, `a_proved_file_has_no_function_without_a_contract`).

#[cfg(verus_keep_ghost)]
use crate::layout::*;
#[cfg(verus_keep_ghost)]
use crate::spec::*;
use crate::{
    Aim, Aims, Answer, Does, Ended, Head, Message, Readings, Refused, Said, THINGS, Thing, Things,
    Unit, VERSION, code, empty,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Reads the message that `frame` is: [`Message::read`].
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_read(frame@) {
            Ok(message) => r is Ok && message_view(r->Ok_0) == message,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
pub(crate) fn read(frame: &[u8]) -> Result<Message, Refused> {
    let mut r = Reader(checked(frame)?);
    let code = r.u8()?;
    let message = fields(code, &mut r)?;
    r.end()?;
    Ok(message)
}

/// A frame's bytes before its check value, which is to be theirs.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_checked(frame@) {
            Ok(body) => r is Ok && r->Ok_0@ == body,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
pub(crate) fn checked(frame: &[u8]) -> Result<&[u8], Refused> {
    if frame.len() < 4 {
        return Err(Refused::Short);
    }
    let (body, sum) = frame.split_at(frame.len() - 4);
    let mut sum = Reader(sum);
    if sum.u32()? == check(body) {
        Ok(body)
    } else {
        Err(Refused::Damaged)
    }
}

/// The CRC-32C of `bytes`: a frame's check value, of all the bytes before it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r == s_check(bytes@),
))]
pub(crate) fn check(bytes: &[u8]) -> u32 {
    crc(0xffff_ffff, bytes) ^ 0xffff_ffff
}

/// The CRC's register after `bytes`, from what it was before them. It halves the bytes, so on the
/// longest frame it is eleven calls deep.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r == s_crc(register, bytes@),
    decreases bytes@.len()
))]
pub(crate) fn crc(register: u32, bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        register
    } else if bytes.len() == 1 {
        byte(register, bytes[0])
    } else {
        let (first, second) = bytes.split_at(bytes.len() / 2);
        crc(crc(register, first), second)
    }
}

/// The CRC's register after one byte: eight shifts.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r == crc_byte(register, b),
))]
pub(crate) fn byte(register: u32, b: u8) -> u32 {
    let r = register ^ (b as u32);
    shift(shift(shift(shift(shift(shift(shift(shift(r))))))))
}

/// The CRC's register after one bit.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r == crc_shift(register),
))]
pub(crate) fn shift(register: u32) -> u32 {
    if register & 1 == 1 {
        (register >> 1) ^ 0x82f6_3b78
    } else {
        register >> 1
    }
}

/// Reads the fields of the message that begins with `code`: what follows that byte.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_fields(code, old(r).0@) {
            Ok((message, rest)) => res is Ok && message_view(res->Ok_0) == message && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
pub(crate) fn fields(code: u8, r: &mut Reader<'_>) -> Result<Message, Refused> {
    Ok(match code {
        code::WHO => Message::Who { brain: r.u32()? },
        code::HOW => Message::How { head: r.head()? },
        code::HELLO => {
            if r.u32()? != VERSION {
                return Err(Refused::Version);
            }
            Message::Hello {
                kind: r.u16()?,
                serial: r.u32()?,
                brain: r.u32()?,
                machine: r.u32()?,
                longest: r.u16()?,
                things: things(r)?,
            }
        }
        code::START => Message::Start {
            head: r.head()?,
            hold: r.u16()?,
        },
        code::TARGET => Message::Target {
            head: r.head()?,
            hold: r.u16()?,
            aims: aims(r)?,
        },
        code::STOP => Message::Stop { head: r.head()? },
        code::STATUS => Message::Status {
            head: r.head()?,
            said: r.said()?,
            readings: readings(r)?,
        },
        _ => return Err(Refused::Kind),
    })
}

/// Reads a list of things: a count of [`THINGS`] at the most, and that many.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_things(old(r).0@) {
            Ok((l, rest)) => res is Ok && things_view(res->Ok_0) == l && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
pub(crate) fn things(r: &mut Reader<'_>) -> Result<Things, Refused> {
    let count = r.u8()?;
    if count as usize > THINGS {
        return Err(Refused::Many);
    }
    let mut all = [empty::THING; THINGS];
    each_thing(r, &mut all, 0, count)?;
    Ok(Things { count, all })
}

/// Reads the things from the one at `at` to the last of `count` into their places.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    requires
        at <= count <= THINGS,
    ensures
        match s_each_thing((count - at) as nat, old(r).0@) {
            Ok((l, rest)) => res is Ok && final(r).0@ == rest
                && final(all)@.subrange(0, count as int) =~= old(all)@.subrange(0, at as int) + l,
            Err(e) => res is Err && res->Err_0 == e,
        },
    decreases count - at
))]
pub(crate) fn each_thing(
    r: &mut Reader<'_>,
    all: &mut [Thing; THINGS],
    at: u8,
    count: u8,
) -> Result<(), Refused> {
    if at == count {
        return Ok(());
    }
    all[at as usize] = r.thing()?;
    each_thing(r, all, at + 1, count)
}

/// Reads a list of aims: a count of [`THINGS`] at the most, and that many.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_aims(old(r).0@) {
            Ok((l, rest)) => res is Ok && aims_view(res->Ok_0) == l && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
pub(crate) fn aims(r: &mut Reader<'_>) -> Result<Aims, Refused> {
    let count = r.u8()?;
    if count as usize > THINGS {
        return Err(Refused::Many);
    }
    let mut all = [empty::AIM; THINGS];
    each_aim(r, &mut all, 0, count)?;
    Ok(Aims { count, all })
}

/// Reads the aims from the one at `at` to the last of `count` into their places.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    requires
        at <= count <= THINGS,
    ensures
        match s_each_aim((count - at) as nat, old(r).0@) {
            Ok((l, rest)) => res is Ok && final(r).0@ == rest
                && final(all)@.subrange(0, count as int) =~= old(all)@.subrange(0, at as int) + l,
            Err(e) => res is Err && res->Err_0 == e,
        },
    decreases count - at
))]
pub(crate) fn each_aim(
    r: &mut Reader<'_>,
    all: &mut [Aim; THINGS],
    at: u8,
    count: u8,
) -> Result<(), Refused> {
    if at == count {
        return Ok(());
    }
    all[at as usize] = r.aim()?;
    each_aim(r, all, at + 1, count)
}

/// Reads a list of readings: a count of [`THINGS`] at the most, and that many.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_readings(old(r).0@) {
            Ok((l, rest)) => res is Ok && readings_view(res->Ok_0) == l && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
pub(crate) fn readings(r: &mut Reader<'_>) -> Result<Readings, Refused> {
    let count = r.u8()?;
    if count as usize > THINGS {
        return Err(Refused::Many);
    }
    let mut all = [0; THINGS];
    each_reading(r, &mut all, 0, count)?;
    Ok(Readings { count, all })
}

/// Reads the readings from the one at `at` to the last of `count` into their places.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    requires
        at <= count <= THINGS,
    ensures
        match s_each_reading((count - at) as nat, old(r).0@) {
            Ok((l, rest)) => res is Ok && final(r).0@ == rest
                && final(all)@.subrange(0, count as int) =~= old(all)@.subrange(0, at as int) + l,
            Err(e) => res is Err && res->Err_0 == e,
        },
    decreases count - at
))]
pub(crate) fn each_reading(
    r: &mut Reader<'_>,
    all: &mut [i32; THINGS],
    at: u8,
    count: u8,
) -> Result<(), Refused> {
    if at == count {
        return Ok(());
    }
    all[at as usize] = r.i32()?;
    each_reading(r, all, at + 1, count)
}

/// The bytes not yet read.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_bytes(old(self).0@, count as int) {
                Ok((bytes, rest)) => r is Ok && r->Ok_0@ == bytes && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn bytes(&mut self, count: usize) -> Result<&'a [u8], Refused> {
        if self.0.len() < count {
            return Err(Refused::Short);
        }
        let (bytes, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(bytes)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u8(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn u8(&mut self) -> Result<u8, Refused> {
        let b = self.bytes(1)?;
        Ok(b[0])
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u16(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn u16(&mut self) -> Result<u16, Refused> {
        let b = self.bytes(2)?;
        Ok((b[0] as u16) | ((b[1] as u16) << 8))
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u32(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn u32(&mut self) -> Result<u32, Refused> {
        let b = self.bytes(4)?;
        Ok((b[0] as u32) | ((b[1] as u32) << 8) | ((b[2] as u32) << 16) | ((b[3] as u32) << 24))
    }

    /// A number that may be below zero, in two's complement.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_i32(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn i32(&mut self) -> Result<i32, Refused> {
        let value = self.u32()?;
        Ok(if value < 0x8000_0000 {
            value as i32
        } else {
            (value as i64 - 0x1_0000_0000) as i32
        })
    }

    /// No or yes.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_bool(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn bool(&mut self) -> Result<bool, Refused> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Refused::Word),
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_does(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn does(&mut self) -> Result<Does, Refused> {
        match self.u8()? {
            1 => Ok(Does::Move),
            2 => Ok(Does::Switch),
            3 => Ok(Does::Sense),
            _ => Err(Refused::Word),
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_unit(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn unit(&mut self) -> Result<Unit, Refused> {
        match self.u8()? {
            0 => Ok(Unit::One),
            1 => Ok(Unit::Micrometre),
            2 => Ok(Unit::Millidegree),
            3 => Ok(Unit::Millivolt),
            4 => Ok(Unit::Milliamp),
            5 => Ok(Unit::MilliCelsius),
            6 => Ok(Unit::Pascal),
            7 => Ok(Unit::Thousandth),
            8 => Ok(Unit::Millinewton),
            _ => Err(Refused::Word),
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_answer(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn answer(&mut self) -> Result<Answer, Refused> {
        match self.u8()? {
            0 => Ok(Answer::Obeyed),
            1 => Ok(Answer::Machine),
            2 => Ok(Answer::Talk),
            3 => Ok(Answer::Count),
            4 => Ok(Answer::Run),
            5 => Ok(Answer::Held),
            6 => Ok(Answer::Limits),
            _ => Err(Refused::Word),
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_ended(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn ended(&mut self) -> Result<Ended, Refused> {
        match self.u8()? {
            0 => Ok(Ended::None),
            1 => Ok(Ended::Stop),
            2 => Ok(Ended::RanOut),
            3 => Ok(Ended::Button),
            4 => Ok(Ended::Wire),
            5 => Ok(Ended::Fault),
            6 => Ok(Ended::Asked),
            7 => Ok(Ended::Clock),
            _ => Err(Refused::Word),
        }
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_head(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn head(&mut self) -> Result<Head, Refused> {
        Ok(Head {
            brain: self.u32()?,
            machine: self.u32()?,
            kind: self.u16()?,
            serial: self.u32()?,
            count: self.u32()?,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_said(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn said(&mut self) -> Result<Said, Refused> {
        Ok(Said {
            answer: self.answer()?,
            run: self.bool()?,
            still: self.bool()?,
            ended: self.ended()?,
            fault: self.u16()?,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_thing(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn thing(&mut self) -> Result<Thing, Refused> {
        Ok(Thing {
            does: self.does()?,
            unit: self.unit()?,
            low: self.i32()?,
            high: self.i32()?,
            fastest: self.u32()?,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_aim(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn aim(&mut self) -> Result<Aim, Refused> {
        Ok(Aim {
            to: self.i32()?,
            fastest: self.u32()?,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            self.0@.len() == 0 ==> r is Ok,
            self.0@.len() != 0 ==> r is Err && r->Err_0 == Refused::Long,
    ))]
    pub(crate) fn end(self) -> Result<(), Refused> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refused::Long)
        }
    }
}
