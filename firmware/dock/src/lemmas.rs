//! The lemmas under the theorem of `layout.rs`: that the reader's specification (`spec.rs`) reads
//! what the layout lays out, field by field and message by message, and that what it reads was
//! laid out. For Verus alone: no other compiler sees this file. Verus checks every one, so
//! nothing here is trusted, and nothing here is code that runs: it is the proof's own text.

use crate::layout::*;
use crate::spec::*;
use crate::*;
use vstd::prelude::*;

verus! {

// ---- numbers and their bytes

proof fn bytes_of_16(v: u16)
    ensures
        ((((v & 0xff) as u8) as u16) | ((((v >> 8) & 0xff) as u8) as u16) << 8) == v,
{
    assert(((((v & 0xff) as u8) as u16) | ((((v >> 8) & 0xff) as u8) as u16) << 8) == v)
        by (bit_vector);
}

proof fn number_of_2(a: u8, b: u8)
    ensures
        ((((a as u16) | ((b as u16) << 8)) & 0xff) as u8) == a,
        (((((a as u16) | ((b as u16) << 8)) >> 8) & 0xff) as u8) == b,
{
    assert(((((a as u16) | ((b as u16) << 8)) & 0xff) as u8) == a) by (bit_vector);
    assert((((((a as u16) | ((b as u16) << 8)) >> 8) & 0xff) as u8) == b) by (bit_vector);
}

proof fn bytes_of_32(v: u32)
    ensures
        ((((v & 0xff) as u8) as u32) | ((((v >> 8) & 0xff) as u8) as u32) << 8
            | ((((v >> 16) & 0xff) as u8) as u32) << 16 | ((((v >> 24) & 0xff) as u8) as u32)
            << 24) == v,
{
    assert(((((v & 0xff) as u8) as u32) | ((((v >> 8) & 0xff) as u8) as u32) << 8
        | ((((v >> 16) & 0xff) as u8) as u32) << 16 | ((((v >> 24) & 0xff) as u8) as u32) << 24)
        == v) by (bit_vector);
}

proof fn number_of_4(a: u8, b: u8, c: u8, d: u8)
    ensures
        ({
            let v = (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24);
            &&& ((v & 0xff) as u8) == a
            &&& (((v >> 8) & 0xff) as u8) == b
            &&& (((v >> 16) & 0xff) as u8) == c
            &&& (((v >> 24) & 0xff) as u8) == d
        }),
{
    let v = (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24);
    assert({
        &&& ((v & 0xff) as u8) == a
        &&& (((v >> 8) & 0xff) as u8) == b
        &&& (((v >> 16) & 0xff) as u8) == c
        &&& (((v >> 24) & 0xff) as u8) == d
    }) by (bit_vector)
        requires
            v == (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24),
    ;
}

// ---- each field: what is laid out is read back, and what is read was laid out so

proof fn read_p8(v: u8, rest: Seq<u8>)
    ensures
        s_u8(p8(v, rest)) == Ok::<(u8, Seq<u8>), Refused>((v, rest)),
{
    reveal(p8);
    let s = p8(v, rest);
    assert(s.subrange(1, s.len() as int) =~= rest);
}

proof fn laid_u8(s: Seq<u8>)
    ensures
        s_u8(s) is Ok ==> s == p8(s_u8(s)->Ok_0.0, s_u8(s)->Ok_0.1),
{
    reveal(p8);
    if s.len() >= 1 {
        assert(s =~= p8(s[0], s.subrange(1, s.len() as int)));
    }
}

proof fn read_p16(v: u16, rest: Seq<u8>)
    ensures
        s_u16(p16(v, rest)) == Ok::<(u16, Seq<u8>), Refused>((v, rest)),
{
    reveal(p16);
    bytes_of_16(v);
    let s = p16(v, rest);
    assert(s[0] == (v & 0xff) as u8);
    assert(s[1] == ((v >> 8) & 0xff) as u8);
    assert(s.subrange(2, s.len() as int) =~= rest);
}

proof fn laid_u16(s: Seq<u8>)
    ensures
        s_u16(s) is Ok ==> s == p16(s_u16(s)->Ok_0.0, s_u16(s)->Ok_0.1),
{
    reveal(p16);
    if s.len() >= 2 {
        number_of_2(s[0], s[1]);
        assert(s =~= p16(le16(s), s.subrange(2, s.len() as int)));
    }
}

/// A number read from its own four bytes, whatever follows them.
proof fn read_e32(v: u32, s: Seq<u8>)
    requires
        s.len() >= 4,
        s.subrange(0, 4) == e32(v),
    ensures
        le32(s) == v,
{
    bytes_of_32(v);
    let four = s.subrange(0, 4);
    assert(s[0] == four[0] && s[1] == four[1] && s[2] == four[2] && s[3] == four[3]);
}

/// Four bytes are those of the number they are read as.
proof fn laid_e32(s: Seq<u8>)
    requires
        s.len() == 4,
    ensures
        s == e32(le32(s)),
{
    number_of_4(s[0], s[1], s[2], s[3]);
    assert(s =~= e32(le32(s)));
}

proof fn read_p32(v: u32, rest: Seq<u8>)
    ensures
        s_u32(p32(v, rest)) == Ok::<(u32, Seq<u8>), Refused>((v, rest)),
{
    reveal(p32);
    let s = p32(v, rest);
    assert(s.subrange(0, 4) =~= e32(v));
    read_e32(v, s);
    assert(s.subrange(4, s.len() as int) =~= rest);
}

proof fn laid_u32(s: Seq<u8>)
    ensures
        s_u32(s) is Ok ==> s == p32(s_u32(s)->Ok_0.0, s_u32(s)->Ok_0.1),
{
    reveal(p32);
    if s.len() >= 4 {
        number_of_4(s[0], s[1], s[2], s[3]);
        assert(s =~= p32(le32(s), s.subrange(4, s.len() as int)));
    }
}

proof fn read_pi32(v: i32, rest: Seq<u8>)
    ensures
        s_i32(pi32(v, rest)) == Ok::<(i32, Seq<u8>), Refused>((v, rest)),
{
    read_p32(complement(v), rest);
}

proof fn laid_i32(s: Seq<u8>)
    ensures
        s_i32(s) is Ok ==> s == pi32(s_i32(s)->Ok_0.0, s_i32(s)->Ok_0.1),
{
    laid_u32(s);
}

proof fn read_p_head(h: Head, rest: Seq<u8>)
    ensures
        s_head(p_head(h, rest)) == Ok::<(Head, Seq<u8>), Refused>((h, rest)),
{
    reveal(p_head);
    let s4 = p32(h.count, rest);
    let s3 = p32(h.serial, s4);
    let s2 = p16(h.kind, s3);
    let s1 = p32(h.machine, s2);
    read_p32(h.brain, s1);
    read_p32(h.machine, s2);
    read_p16(h.kind, s3);
    read_p32(h.serial, s4);
    read_p32(h.count, rest);
}

proof fn laid_head(s: Seq<u8>)
    ensures
        s_head(s) is Ok ==> s == p_head(s_head(s)->Ok_0.0, s_head(s)->Ok_0.1),
{
    reveal(p_head);
    if s_head(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u32(s1);
        let s2 = s_u32(s1)->Ok_0.1;
        laid_u16(s2);
        let s3 = s_u16(s2)->Ok_0.1;
        laid_u32(s3);
        let s4 = s_u32(s3)->Ok_0.1;
        laid_u32(s4);
    }
}

proof fn read_p_said(v: Said, rest: Seq<u8>)
    ensures
        s_said(p_said(v, rest)) == Ok::<(Said, Seq<u8>), Refused>((v, rest)),
{
    reveal(p_said);
    let s4 = p16(v.fault, rest);
    let s3 = p_ended(v.ended, s4);
    let s2 = p_bool(v.still, s3);
    let s1 = p_bool(v.run, s2);
    let s0 = p_answer(v.answer, s1);
    reveal(p8);
    read_p8(s0[0], s1);
    read_p8(s1[0], s2);
    read_p8(s2[0], s3);
    read_p8(s3[0], s4);
    read_p16(v.fault, rest);
}

proof fn laid_said(s: Seq<u8>)
    ensures
        s_said(s) is Ok ==> s == p_said(s_said(s)->Ok_0.0, s_said(s)->Ok_0.1),
{
    reveal(p_said);
    if s_said(s) is Ok {
        laid_u8(s);
        let s1 = s_u8(s)->Ok_0.1;
        laid_u8(s1);
        let s2 = s_u8(s1)->Ok_0.1;
        laid_u8(s2);
        let s3 = s_u8(s2)->Ok_0.1;
        laid_u8(s3);
        let s4 = s_u8(s3)->Ok_0.1;
        laid_u16(s4);
    }
}

proof fn read_p_thing(t: Thing, rest: Seq<u8>)
    ensures
        s_thing(p_thing(t, rest)) == Ok::<(Thing, Seq<u8>), Refused>((t, rest)),
{
    reveal(p_thing);
    let s4 = p32(t.fastest, rest);
    let s3 = pi32(t.high, s4);
    let s2 = pi32(t.low, s3);
    let s1 = p_unit(t.unit, s2);
    let s0 = p_does(t.does, s1);
    reveal(p8);
    read_p8(s0[0], s1);
    read_p8(s1[0], s2);
    read_pi32(t.low, s3);
    read_pi32(t.high, s4);
    read_p32(t.fastest, rest);
}

proof fn laid_thing(s: Seq<u8>)
    ensures
        s_thing(s) is Ok ==> s == p_thing(s_thing(s)->Ok_0.0, s_thing(s)->Ok_0.1),
{
    reveal(p_thing);
    if s_thing(s) is Ok {
        laid_u8(s);
        let s1 = s_u8(s)->Ok_0.1;
        laid_u8(s1);
        let s2 = s_u8(s1)->Ok_0.1;
        laid_i32(s2);
        let s3 = s_i32(s2)->Ok_0.1;
        laid_i32(s3);
        let s4 = s_i32(s3)->Ok_0.1;
        laid_u32(s4);
    }
}

proof fn read_p_aim(a: Aim, rest: Seq<u8>)
    ensures
        s_aim(p_aim(a, rest)) == Ok::<(Aim, Seq<u8>), Refused>((a, rest)),
{
    reveal(p_aim);
    read_pi32(a.to, p32(a.fastest, rest));
    read_p32(a.fastest, rest);
}

proof fn laid_aim(s: Seq<u8>)
    ensures
        s_aim(s) is Ok ==> s == p_aim(s_aim(s)->Ok_0.0, s_aim(s)->Ok_0.1),
{
    reveal(p_aim);
    if s_aim(s) is Ok {
        laid_i32(s);
        laid_u32(s_i32(s)->Ok_0.1);
    }
}

// ---- lists

proof fn read_p_each_thing(l: Seq<Thing>, rest: Seq<u8>)
    ensures
        s_each_thing(l.len(), p_each_thing(l, rest)) == Ok::<(Seq<Thing>, Seq<u8>), Refused>(
            (l, rest),
        ),
    decreases l.len(),
{
    if l.len() == 0 {
        assert(l =~= Seq::<Thing>::empty());
    } else {
        read_p_thing(l[0], p_each_thing(l.drop_first(), rest));
        read_p_each_thing(l.drop_first(), rest);
        assert(seq![l[0]] + l.drop_first() =~= l);
    }
}

proof fn laid_each_thing(n: nat, s: Seq<u8>)
    ensures
        s_each_thing(n, s) is Ok ==> s_each_thing(n, s)->Ok_0.0.len() == n && s == p_each_thing(
            s_each_thing(n, s)->Ok_0.0,
            s_each_thing(n, s)->Ok_0.1,
        ),
    decreases n,
{
    if n > 0 && s_each_thing(n, s) is Ok {
        laid_thing(s);
        let (first, rest) = s_thing(s)->Ok_0;
        laid_each_thing((n - 1) as nat, rest);
        let l = s_each_thing((n - 1) as nat, rest)->Ok_0.0;
        assert((seq![first] + l).drop_first() =~= l);
    }
}

proof fn read_p_each_aim(l: Seq<Aim>, rest: Seq<u8>)
    ensures
        s_each_aim(l.len(), p_each_aim(l, rest)) == Ok::<(Seq<Aim>, Seq<u8>), Refused>((l, rest)),
    decreases l.len(),
{
    if l.len() == 0 {
        assert(l =~= Seq::<Aim>::empty());
    } else {
        read_p_aim(l[0], p_each_aim(l.drop_first(), rest));
        read_p_each_aim(l.drop_first(), rest);
        assert(seq![l[0]] + l.drop_first() =~= l);
    }
}

proof fn laid_each_aim(n: nat, s: Seq<u8>)
    ensures
        s_each_aim(n, s) is Ok ==> s_each_aim(n, s)->Ok_0.0.len() == n && s == p_each_aim(
            s_each_aim(n, s)->Ok_0.0,
            s_each_aim(n, s)->Ok_0.1,
        ),
    decreases n,
{
    if n > 0 && s_each_aim(n, s) is Ok {
        laid_aim(s);
        let (first, rest) = s_aim(s)->Ok_0;
        laid_each_aim((n - 1) as nat, rest);
        let l = s_each_aim((n - 1) as nat, rest)->Ok_0.0;
        assert((seq![first] + l).drop_first() =~= l);
    }
}

proof fn read_p_each_reading(l: Seq<i32>, rest: Seq<u8>)
    ensures
        s_each_reading(l.len(), p_each_reading(l, rest)) == Ok::<(Seq<i32>, Seq<u8>), Refused>(
            (l, rest),
        ),
    decreases l.len(),
{
    if l.len() == 0 {
        assert(l =~= Seq::<i32>::empty());
    } else {
        read_pi32(l[0], p_each_reading(l.drop_first(), rest));
        read_p_each_reading(l.drop_first(), rest);
        assert(seq![l[0]] + l.drop_first() =~= l);
    }
}

proof fn laid_each_reading(n: nat, s: Seq<u8>)
    ensures
        s_each_reading(n, s) is Ok ==> s_each_reading(n, s)->Ok_0.0.len() == n && s
            == p_each_reading(s_each_reading(n, s)->Ok_0.0, s_each_reading(n, s)->Ok_0.1),
    decreases n,
{
    if n > 0 && s_each_reading(n, s) is Ok {
        laid_i32(s);
        let (first, rest) = s_i32(s)->Ok_0;
        laid_each_reading((n - 1) as nat, rest);
        let l = s_each_reading((n - 1) as nat, rest)->Ok_0.0;
        assert((seq![first] + l).drop_first() =~= l);
    }
}

proof fn read_p_things(l: Seq<Thing>, rest: Seq<u8>)
    requires
        l.len() <= 16,
    ensures
        s_things(p_things(l, rest)) == Ok::<(Seq<Thing>, Seq<u8>), Refused>((l, rest)),
{
    reveal(p_things);
    read_p8(l.len() as u8, p_each_thing(l, rest));
    read_p_each_thing(l, rest);
}

proof fn laid_things(s: Seq<u8>)
    ensures
        s_things(s) is Ok ==> s_things(s)->Ok_0.0.len() <= 16 && s == p_things(
            s_things(s)->Ok_0.0,
            s_things(s)->Ok_0.1,
        ),
{
    reveal(p_things);
    if s_things(s) is Ok {
        laid_u8(s);
        laid_each_thing(s_u8(s)->Ok_0.0 as nat, s_u8(s)->Ok_0.1);
    }
}

proof fn read_p_aims(l: Seq<Aim>, rest: Seq<u8>)
    requires
        l.len() <= 16,
    ensures
        s_aims(p_aims(l, rest)) == Ok::<(Seq<Aim>, Seq<u8>), Refused>((l, rest)),
{
    reveal(p_aims);
    read_p8(l.len() as u8, p_each_aim(l, rest));
    read_p_each_aim(l, rest);
}

proof fn laid_aims(s: Seq<u8>)
    ensures
        s_aims(s) is Ok ==> s_aims(s)->Ok_0.0.len() <= 16 && s == p_aims(
            s_aims(s)->Ok_0.0,
            s_aims(s)->Ok_0.1,
        ),
{
    reveal(p_aims);
    if s_aims(s) is Ok {
        laid_u8(s);
        laid_each_aim(s_u8(s)->Ok_0.0 as nat, s_u8(s)->Ok_0.1);
    }
}

proof fn read_p_readings(l: Seq<i32>, rest: Seq<u8>)
    requires
        l.len() <= 16,
    ensures
        s_readings(p_readings(l, rest)) == Ok::<(Seq<i32>, Seq<u8>), Refused>((l, rest)),
{
    reveal(p_readings);
    read_p8(l.len() as u8, p_each_reading(l, rest));
    read_p_each_reading(l, rest);
}

proof fn laid_readings(s: Seq<u8>)
    ensures
        s_readings(s) is Ok ==> s_readings(s)->Ok_0.0.len() <= 16 && s == p_readings(
            s_readings(s)->Ok_0.0,
            s_readings(s)->Ok_0.1,
        ),
{
    reveal(p_readings);
    if s_readings(s) is Ok {
        laid_u8(s);
        laid_each_reading(s_u8(s)->Ok_0.0 as nat, s_u8(s)->Ok_0.1);
    }
}

// ---- each message's fields

proof fn read_p_fields(m: MessageV, rest: Seq<u8>)
    requires
        wf(m),
    ensures
        s_fields(code_of(m), p_fields(m, rest)) == Ok::<(MessageV, Seq<u8>), Refused>((m, rest)),
{
    match m {
        MessageV::Who { brain } => {
            read_p32(brain, rest);
        },
        MessageV::How { head } => {
            read_p_head(head, rest);
        },
        MessageV::Hello { kind, serial, brain, machine, longest, things } => {
            let s5 = p_things(things, rest);
            let s4 = p16(longest, s5);
            let s3 = p32(machine, s4);
            let s2 = p32(brain, s3);
            let s1 = p32(serial, s2);
            read_p32(VERSION, p16(kind, s1));
            read_p16(kind, s1);
            read_p32(serial, s2);
            read_p32(brain, s3);
            read_p32(machine, s4);
            read_p16(longest, s5);
            read_p_things(things, rest);
        },
        MessageV::Start { head, hold } => {
            read_p_head(head, p16(hold, rest));
            read_p16(hold, rest);
        },
        MessageV::Target { head, hold, aims } => {
            read_p_head(head, p16(hold, p_aims(aims, rest)));
            read_p16(hold, p_aims(aims, rest));
            read_p_aims(aims, rest);
        },
        MessageV::Stop { head } => {
            read_p_head(head, rest);
        },
        MessageV::Status { head, said, readings } => {
            read_p_head(head, p_said(said, p_readings(readings, rest)));
            read_p_said(said, p_readings(readings, rest));
            read_p_readings(readings, rest);
        },
    }
}

proof fn laid_hello(s: Seq<u8>)
    ensures
        s_hello(s) is Ok ==> ({
            let (m, rest) = s_hello(s)->Ok_0;
            code_of(m) == 3 && wf(m) && s == p_fields(m, rest)
        }),
{
    if s_hello(s) is Ok {
        laid_u32(s);
        let s0 = s_u32(s)->Ok_0.1;
        laid_u16(s0);
        let s1 = s_u16(s0)->Ok_0.1;
        laid_u32(s1);
        let s2 = s_u32(s1)->Ok_0.1;
        laid_u32(s2);
        let s3 = s_u32(s2)->Ok_0.1;
        laid_u32(s3);
        let s4 = s_u32(s3)->Ok_0.1;
        laid_u16(s4);
        laid_things(s_u16(s4)->Ok_0.1);
    }
}

proof fn laid_fields(code: u8, s: Seq<u8>)
    ensures
        s_fields(code, s) is Ok ==> ({
            let (m, rest) = s_fields(code, s)->Ok_0;
            code_of(m) == code && wf(m) && s == p_fields(m, rest)
        }),
{
    if s_fields(code, s) is Ok {
        laid_u32(s);
        laid_hello(s);
        laid_head(s);
        if s_head(s) is Ok {
            let after = s_head(s)->Ok_0.1;
            laid_u16(after);
            if s_u16(after) is Ok {
                laid_aims(s_u16(after)->Ok_0.1);
            }
            laid_said(after);
            if s_said(after) is Ok {
                laid_readings(s_said(after)->Ok_0.1);
            }
        }
    }
}

// ---- the check value

/// The CRC of bytes and then more is the second's, from the register the first leave.
proof fn crc_goes_on(register: u32, a: Seq<u8>, b: Seq<u8>)
    ensures
        crc_of(register, a + b) == crc_of(crc_of(register, a), b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
    } else {
        assert((a + b).drop_last() =~= a + b.drop_last());
        crc_goes_on(register, a, b.drop_last());
    }
}

/// Taken by halves, as the code does, the CRC is what it is a byte at a time.
proof fn by_halves(register: u32, s: Seq<u8>)
    ensures
        s_crc(register, s) == crc_of(register, s),
    decreases s.len(),
{
    if s.len() == 1 {
        assert(s.drop_last() =~= Seq::<u8>::empty());
        assert(crc_of(register, s.drop_last()) == register);
    } else if s.len() > 1 {
        let half = (s.len() / 2) as int;
        let a = s.subrange(0, half);
        let b = s.subrange(half, s.len() as int);
        by_halves(register, a);
        by_halves(crc_of(register, a), b);
        crc_goes_on(register, a, b);
        assert(a + b =~= s);
    }
}

proof fn read_checked(b: Seq<u8>)
    ensures
        s_checked(b + e32(check_of(b))) == Ok::<Seq<u8>, Refused>(b),
{
    let f = b + e32(check_of(b));
    let four = f.subrange(f.len() - 4, f.len() as int);
    assert(four =~= e32(check_of(b)));
    assert(four.subrange(0, 4) =~= four);
    read_e32(check_of(b), four);
    assert(f.subrange(0, f.len() - 4) =~= b);
    by_halves(0xffff_ffff, b);
}

proof fn laid_checked(f: Seq<u8>)
    ensures
        s_checked(f) is Ok ==> f == s_checked(f)->Ok_0 + e32(check_of(s_checked(f)->Ok_0)),
{
    if s_checked(f) is Ok {
        let b = f.subrange(0, f.len() - 4);
        let four = f.subrange(f.len() - 4, f.len() as int);
        laid_e32(four);
        by_halves(0xffff_ffff, b);
        assert(f =~= b + four);
    }
}

// ---- a frame

pub proof fn a_frame_is_read_as_its_message(m: MessageV)
    requires
        wf(m),
    ensures
        s_read(frame(m)) == Ok::<MessageV, Refused>(m),
{
    read_checked(body(m));
    read_p8(code_of(m), p_fields(m, Seq::<u8>::empty()));
    read_p_fields(m, Seq::<u8>::empty());
}

pub proof fn what_is_read_is_the_frame_s_message(f: Seq<u8>)
    ensures
        s_read(f) is Ok ==> wf(s_read(f)->Ok_0) && f == frame(s_read(f)->Ok_0),
{
    if s_read(f) is Ok {
        laid_checked(f);
        let b = s_checked(f)->Ok_0;
        laid_u8(b);
        let (code, s) = s_u8(b)->Ok_0;
        laid_fields(code, s);
        assert(s_fields(code, s)->Ok_0.1 =~= Seq::<u8>::empty());
    }
}

// ---- how long a frame is

proof fn how_long_things_are(l: Seq<Thing>)
    ensures
        p_each_thing(l, Seq::<u8>::empty()).len() == 14 * l.len(),
    decreases l.len(),
{
    reveal(p_thing);
    reveal(p8);
    reveal(p32);
    if l.len() > 0 {
        how_long_things_are(l.drop_first());
    }
}

proof fn how_long_aims_are(l: Seq<Aim>)
    ensures
        p_each_aim(l, Seq::<u8>::empty()).len() == 8 * l.len(),
    decreases l.len(),
{
    reveal(p_aim);
    reveal(p32);
    if l.len() > 0 {
        how_long_aims_are(l.drop_first());
    }
}

proof fn how_long_readings_are(l: Seq<i32>)
    ensures
        p_each_reading(l, Seq::<u8>::empty()).len() == 4 * l.len(),
    decreases l.len(),
{
    reveal(p32);
    if l.len() > 0 {
        how_long_readings_are(l.drop_first());
    }
}

pub proof fn how_long_a_body_is(m: MessageV)
    requires
        wf(m),
    ensures
        body(m).len() <= 246,
{
    reveal(p8);
    reveal(p16);
    reveal(p32);
    reveal(p_head);
    reveal(p_said);
    reveal(p_things);
    reveal(p_aims);
    reveal(p_readings);
    match m {
        MessageV::Hello { things, .. } => how_long_things_are(things),
        MessageV::Target { aims, .. } => how_long_aims_are(aims),
        MessageV::Status { readings, .. } => how_long_readings_are(readings),
        _ => {},
    }
}

} // verus!
