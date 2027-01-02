//! The meter's rules, on a pin and a clock that are a script.

use super::*;

/// A pin whose level is a rule of the time, in nanoseconds, and a clock that goes on by `step`
/// with every look at either.
struct Pin {
    ns: u64,
    step: u64,
    /// What the clock read when the script began, in microseconds.
    from: u32,
    level: Box<dyn Fn(u64) -> bool>,
    looks: u64,
    /// How many times the pin has risen by a time, which the chip's own count has, from
    /// whatever that count read when the script began.
    rose: Box<dyn Fn(u64) -> u64>,
    counted_from: u16,
}

impl Pin {
    fn new(step: u64, level: impl Fn(u64) -> bool + 'static) -> Self {
        Self {
            ns: 0,
            step,
            from: 0,
            level: Box::new(level),
            looks: 0,
            rose: Box::new(|_| 0),
            counted_from: 0,
        }
    }

    /// High for the first half of every `period` nanoseconds.
    fn train(period: u64) -> Self {
        Self {
            rose: Box::new(move |ns| ns / period),
            ..Self::new(150, move |ns| ns % period < period / 2)
        }
    }

    /// Low, but for `rises` pulses of a microsecond each that begin `every` nanoseconds apart,
    /// the first at `from`.
    fn few(rises: u64, from: u64, every: u64) -> Self {
        let within = move |ns: u64| ns >= from && (ns - from) / every < rises;
        Self {
            rose: Box::new(move |ns| match ns >= from {
                true => ((ns - from) / every + 1).min(rises),
                false => 0,
            }),
            ..Self::new(150, move |ns| within(ns) && (ns - from) % every < 1_000)
        }
    }
}

impl Chip for Pin {
    fn now(&mut self) -> u32 {
        self.ns += self.step;
        self.looks += 1;
        self.from.wrapping_add((self.ns / 1_000) as u32)
    }

    fn high(&mut self) -> bool {
        self.ns += self.step;
        (self.level)(self.ns)
    }

    fn rises(&mut self) -> u16 {
        self.counted_from.wrapping_add((self.rose)(self.ns) as u16)
    }
}

/// A computer that takes `room` bytes at a time.
struct Out {
    open: bool,
    room: usize,
    got: Vec<u8>,
    /// Whether it has sent anything that the meter has not asked after yet.
    sent: bool,
}

impl Out {
    fn taking(room: usize) -> Self {
        Self {
            open: true,
            room,
            got: Vec::new(),
            sent: false,
        }
    }

    fn lines(&self) -> Vec<String> {
        let text = String::from_utf8(self.got.clone()).unwrap();
        text.split_inclusive('\n').map(str::to_owned).collect()
    }

    /// The reports it was told, after the name.
    fn reports(&self) -> Vec<Report> {
        let lines = self.lines();
        assert_eq!(lines[0], format!("{NAME} {WINDOW} {WINDOWS}\n"));
        lines[1..]
            .iter()
            .map(|line| Report::read(line).unwrap_or_else(|| panic!("{line:?}")))
            .collect()
    }
}

impl Port for Out {
    fn open(&self) -> bool {
        self.open
    }

    fn asked(&mut self) -> bool {
        std::mem::take(&mut self.sent)
    }

    fn give(&mut self, bytes: &[u8]) -> usize {
        let taken = bytes.len().min(self.room);
        self.got.extend(&bytes[..taken]);
        taken
    }
}

/// Turns until the computer has `reports` of them, with `between` nanoseconds gone between two
/// turns, in which the pin is not watched.
fn told(pin: &mut Pin, out: &mut Out, reports: usize, between: u64) -> Vec<Report> {
    let mut meter = Meter::default();
    // A stretch for each of a report's, and a turn for each byte of a line at the most.
    for _ in 0..(reports + 1) * (WINDOWS as usize + LINE) {
        if out.lines().len() > reports && out.got.ends_with(b"\n") {
            return out.reports();
        }
        meter.turn(pin, out);
        pin.ns += between;
    }
    panic!("{} lines after all those turns", out.lines().len());
}

/// 20,000 pulses a second, each time 50 microseconds: every one is told as 49, 50 or 51, since
/// a rise is timed to the microsecond it was found in, and all together as 50 to a hundredth.
#[test]
fn a_steady_train_is_told_as_it_is() {
    let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
    let reports = told(&mut pin, &mut out, 3, 40_000);
    assert_eq!(reports.len(), 3);
    for (number, report) in reports.iter().enumerate() {
        assert_eq!(report.number, number as u32);
        // A stretch of 8 ms has 160 rises, or one fewer, and a time fewer than rises.
        assert!((158 * WINDOWS..=159 * WINDOWS).contains(&report.times));
        assert!(report.least >= 49 && report.most <= 51, "{report:?}");
        let mean = report.sum as f64 / f64::from(report.times);
        assert!((mean - 50.0).abs() < 0.01, "{mean}");
        assert_eq!(report.silent, 0);
        // The first may be any of the three, so the others are up to two from it.
        assert_eq!(
            (&report.by[..2], &report.by[7..]),
            (&[0; 2][..], &[0; 2][..])
        );
    }
}

/// A time is from one rise to the next, whenever the pin fell between them: rises that come
/// every 100 microseconds are told as 99 to 101, with falls that come 10 to 70 after them.
#[test]
fn a_time_is_from_one_rise_to_the_next() {
    let level = |ns: u64| ns % 100_000 < 10_000 + ns / 100_000 % 7 * 10_000;
    let (mut pin, mut out) = (Pin::new(150, level), Out::taking(63));
    for report in told(&mut pin, &mut out, 2, 0) {
        assert!((78 * WINDOWS..=79 * WINDOWS).contains(&report.times));
        assert!(report.least >= 99 && report.most <= 101, "{report:?}");
    }
}

/// A report is just what its times were: how many, the first, the least, the most, all of them
/// together, and how far each was from the first, with four and more in one place.
#[test]
fn a_report_is_just_what_its_times_were() {
    let mut report = Report::default();
    for time in [50, 49, 51, 58, 44, 50, 54, 46] {
        report.took(time);
    }
    let told = Report {
        times: 8,
        first: 50,
        least: 44,
        most: 58,
        sum: 402,
        by: [2, 0, 0, 1, 2, 1, 0, 0, 2],
        ..Report::default()
    };
    assert_eq!(report, told);
    assert_eq!(
        report.line().as_str(),
        "p 0 8 50 44 58 402 2 0 0 1 2 1 0 0 2 0 l 0\n"
    );
}

/// One time of 80 microseconds among those of 50 is the most, and is counted in the last place.
#[test]
fn one_long_time_among_many_is_found() {
    // The rise that would come at 20 ms comes 30 microseconds late, and all after it too.
    let late = |ns: u64| match ns {
        0..20_000_000 => ns % 50_000 < 25_000,
        20_000_000..20_030_000 => false,
        _ => (ns - 30_000) % 50_000 < 25_000,
    };
    let (mut pin, mut out) = (Pin::new(150, late), Out::taking(63));
    let report = told(&mut pin, &mut out, 1, 40_000)[0];
    assert!((79..=81).contains(&report.most), "{report:?}");
    assert_eq!(report.by[8], 1);
    assert_eq!(report.by.iter().sum::<u32>(), report.times);
    assert!(report.least >= 49);

    // And one of 20 is the least, in the first place: a rise at 20 ms as before, and the next
    // 20 microseconds after it. The pulses are short, so that the pin is low again by then.
    let early = |ns: u64| match ns {
        0..20_020_000 => ns % 50_000 < 5_000,
        _ => (ns - 20_000) % 50_000 < 5_000,
    };
    let (mut pin, mut out) = (Pin::new(150, early), Out::taking(63));
    let report = told(&mut pin, &mut out, 1, 40_000)[0];
    assert!((19..=21).contains(&report.least), "{report:?}");
    assert_eq!(report.by[0], 1);
    assert!(report.most <= 51);
}

/// The time from the last rise of one stretch to the first of the next is no time between two
/// pulses, however long the meter was away, and is not taken for one.
#[test]
fn what_falls_between_two_stretches_is_not_timed() {
    for away in [0, 40_000, 3_000_000, 1_000_000_000] {
        let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
        let report = told(&mut pin, &mut out, 1, away)[0];
        assert!(
            report.least >= 49 && report.most <= 51,
            "{away}: {report:?}"
        );
    }
}

/// A pin that stands still has no times, and the report says how it reads.
#[test]
fn a_pin_that_stands_still_is_told_as_silent() {
    for high in [true, false] {
        let (mut pin, mut out) = (Pin::new(150, move |_| high), Out::taking(63));
        let report = told(&mut pin, &mut out, 1, 40_000)[0];
        let none = Report {
            silent: WINDOWS,
            high,
            ..Report::default()
        };
        assert_eq!(report, none);
        let level = if high { 'h' } else { 'l' };
        let line = format!("p 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 100 {level} 0\n");
        assert_eq!(out.lines()[1], line);
    }
    // One rise in a stretch is no time either.
    let once = |ns: u64| ns % 8_000_000 > 4_000_000;
    let (mut pin, mut out) = (Pin::new(150, once), Out::taking(63));
    let report = told(&mut pin, &mut out, 1, 0)[0];
    assert_eq!((report.times, report.silent), (0, WINDOWS));
}

/// A line is read back as the report it was made of, the longest too, and a line that is not
/// whole is none.
#[test]
fn a_line_is_read_back_as_it_was_told() {
    let most = Report {
        number: u32::MAX,
        times: u32::MAX,
        first: u32::MAX,
        least: u32::MAX,
        most: u32::MAX,
        sum: u64::MAX,
        by: [0, 0, 0, 0, u32::MAX, 0, 0, 0, 0],
        silent: u32::MAX,
        high: true,
        rises: u64::MAX,
    };
    let usual = Report {
        number: 7,
        times: 15_900,
        first: 50,
        least: 49,
        most: 83,
        sum: 795_033,
        by: [0, 0, 0, 120, 15_600, 179, 0, 0, 1],
        silent: 0,
        high: false,
        rises: 1_234_567,
    };
    for report in [most, usual, Report::default()] {
        let line = report.line();
        assert_eq!(Report::read(line.as_str()), Some(report));
        assert!(line.as_str().len() <= LINE);
    }
    // The longest that can be written, which no report that is whole has.
    let longest = Report {
        by: [u32::MAX; PLACES],
        ..most
    };
    assert_eq!(longest.line().as_str().len(), 211);
    assert!(
        longest
            .line()
            .as_str()
            .ends_with(" h 18446744073709551615\n")
    );
    let line = "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 1234567\n";
    assert_eq!(usual.line().as_str(), line);

    let not = [
        // Cut short, with and without its end, and as the first meter told one.
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l\n",
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 1234567",
        // A count that is one off, so the places don't come to the times.
        "p 7 15900 50 49 83 795033 0 0 0 121 15600 179 0 0 1 0 l 1234567\n",
        // A word too many, a number written another way, another letter, and the name.
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 1234567 0\n",
        "p 07 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 1234567\n",
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 01234567\n",
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 x 1234567\n",
        "q 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 1234567\n",
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 4294967296 l 1234567\n",
        "p 7 15900 50 49 83 795033 0 0 0 120 15600 179 0 0 1 0 l 18446744073709551616\n",
        "tentzhen pulse meter 2 8000 100\n",
        "",
    ];
    for line in not {
        assert_eq!(Report::read(line), None, "{line:?}");
    }
}

/// With nobody at the port the pin is not watched. A port that is opened is told the name first
/// and its reports from 0, and again when it is opened a second time.
#[test]
fn a_port_that_is_opened_is_told_the_name_and_then_reports_from_the_first() {
    let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
    let mut meter = Meter::default();
    out.open = false;
    for _ in 0..1_000 {
        meter.turn(&mut pin, &mut out);
    }
    assert_eq!((pin.looks, out.got.len()), (0, 0));

    for _ in 0..2 {
        out.open = true;
        out.got.clear();
        let mut turns = 0;
        while out.lines().len() < 3 || !out.got.ends_with(b"\n") {
            meter.turn(&mut pin, &mut out);
            turns += 1;
            assert!(turns < 3 * (WINDOWS as usize + LINE), "no second report");
        }
        let numbers: Vec<u32> = out.reports().iter().map(|report| report.number).collect();
        assert_eq!(numbers, [0, 1]);
        out.open = false;
        meter.turn(&mut pin, &mut out);
    }
    assert_eq!(hello().as_str(), "tentzhen pulse meter 2 8000 100\n");
}

/// Anything the computer sends begins the reports again, wherever it falls: the line that was
/// being told is whole, the name comes next, and then a report numbered 0 whose stretches all
/// began after the computer sent.
#[test]
fn what_the_computer_sends_begins_the_reports_again() {
    let name = format!("{NAME} {WINDOW} {WINDOWS}\n");
    // It falls before the first turn, in the name, in a stretch, and in a report's line.
    for falls in (0..40).chain([150, 201, 203, 215, 260, 302]) {
        let (mut pin, mut out) = (Pin::train(50_000), Out::taking(9));
        let mut meter = Meter::default();
        for _ in 0..falls {
            meter.turn(&mut pin, &mut out);
        }
        let (before, then) = (out.got.len(), pin.ns);
        out.sent = true;
        // Until the computer has a report that came after a name that came after it sent.
        let has_it = |out: &Out| {
            let after = String::from_utf8(out.got[before..].to_vec()).unwrap();
            let lines: Vec<&str> = after.split_inclusive('\n').collect();
            let named = lines.iter().rposition(|line| *line == name);
            named.is_some_and(|at| lines[at + 1..].iter().any(|line| line.ends_with('\n')))
        };
        let mut stretches = 0;
        while !has_it(&out) {
            let was = pin.looks;
            meter.turn(&mut pin, &mut out);
            stretches += u32::from(pin.looks > was);
            assert!(pin.ns < then + 3_000_000_000, "{falls}");
        }
        let lines = out.lines();
        let names: Vec<usize> = (0..lines.len()).filter(|at| lines[*at] == name).collect();
        // Before its first turn the meter has no name to tell yet, and tells it once.
        assert_eq!(
            names.len(),
            2 - usize::from(falls == 0),
            "{falls}: {lines:?}"
        );
        let again = *names.last().unwrap();
        for line in &lines[..again] {
            assert!(
                *line == name || Report::read(line).is_some(),
                "{falls}: {line:?}"
            );
        }
        let first = Report::read(&lines[again + 1]).unwrap();
        assert_eq!(first.number, 0, "{falls}");
        assert!(first.times >= 158 * WINDOWS, "{falls}");
        // Every stretch of that report was after the computer sent.
        assert!(stretches >= WINDOWS, "{falls}: {stretches}");
        assert!(!out.sent);
    }
}

/// A computer that takes a byte at a time, or seven, gets the same lines as one that takes a
/// packet, and the pin is not watched while a line waits.
#[test]
fn a_port_that_takes_little_gets_the_lines_whole() {
    let whole = {
        let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
        told(&mut pin, &mut out, 2, 0);
        out.lines()
    };
    for room in [1, 7, 200] {
        let (mut pin, mut out) = (Pin::train(50_000), Out::taking(room));
        told(&mut pin, &mut out, 2, 0);
        assert_eq!(out.lines(), whole, "{room}");
    }
    // A port that takes nothing is not watched past: the meter waits with its line.
    let (mut pin, mut out) = (Pin::train(50_000), Out::taking(0));
    let mut meter = Meter::default();
    for _ in 0..1_000 {
        meter.turn(&mut pin, &mut out);
    }
    assert_eq!((pin.looks, out.got.len()), (0, 0));
}

/// The clock's count goes round after 71 minutes, and the times are the same across that.
#[test]
fn the_clock_may_go_round() {
    let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
    pin.from = u32::MAX - 300_000;
    let reports = told(&mut pin, &mut out, 2, 40_000);
    for report in reports {
        assert!(report.least >= 49 && report.most <= 51, "{report:?}");
        assert!(report.times >= 158 * WINDOWS);
    }
}

/// A stretch is as long as it says and a look more, and a report is of a hundred of them.
#[test]
fn a_stretch_is_as_long_as_it_says() {
    let (mut pin, mut out) = (Pin::new(150, |_| true), Out::taking(63));
    let mut meter = Meter::default();
    // The name first, which takes two turns: to have it to tell, and to tell it.
    meter.turn(&mut pin, &mut out);
    meter.turn(&mut pin, &mut out);
    assert_eq!((pin.ns, out.lines().len()), (0, 1));
    meter.turn(&mut pin, &mut out);
    let stretch = pin.ns;
    assert!((8_000_000..8_001_500).contains(&stretch), "{stretch}");
    for _ in 1..WINDOWS {
        assert_eq!(out.lines().len(), 1);
        meter.turn(&mut pin, &mut out);
    }
    meter.turn(&mut pin, &mut out);
    assert_eq!(out.lines().len(), 2);
    assert_eq!((WINDOW, WINDOWS, PLACES), (8_000, 100, 9));
}

/// What each of some reports says of the rises.
fn rises(reports: &[Report]) -> Vec<u64> {
    reports.iter().map(|report| report.rises).collect()
}

/// Every rise is counted, by the chip's own count, whether the pin was being watched or not.
/// Forty short pulses come while the first report's stretches go by, some of them in the time
/// between two stretches, when the pin is not looked at: each report has forty.
#[test]
fn every_rise_is_counted_watched_or_not() {
    // A turn is a stretch of 8 ms and then 2 ms away, and the pulses are 3.7 ms apart.
    let (from, every) = (8_500_000, 3_700_000);
    let mut pin = Pin::few(40, from, every);
    let (mut out, mut meter) = (Out::taking(63), Meter::default());
    // When each turn that looked at the pin began and ended, by the pin's own clock.
    let mut watched = Vec::new();
    while out.lines().len() < 4 || !out.got.ends_with(b"\n") {
        let (began, looks) = (pin.ns, pin.looks);
        meter.turn(&mut pin, &mut out);
        if pin.looks > looks {
            watched.push(began..=pin.ns);
        }
        pin.ns += 2_000_000;
    }
    let away = (0..40).filter(|pulse| {
        let rose = from + pulse * every;
        !watched.iter().any(|turn| turn.contains(&rose))
    });
    assert!((5..=12).contains(&away.count()));
    assert_eq!(rises(&out.reports()), [40, 40, 40]);
    assert!(out.lines()[1].ends_with(" l 40\n"));

    // Twenty thousand a second for three reports: what each tells is what the pin's own rule
    // gives for a moment between that report's last stretch and the telling of its line, in
    // which at most one more pulse came.
    let (mut pin, mut out) = (Pin::train(50_000), Out::taking(63));
    let mut meter = Meter::default();
    let mut rose = Vec::new();
    while rose.len() < 3 {
        let (lines, before) = (out.lines().len(), (pin.rose)(pin.ns));
        meter.turn(&mut pin, &mut out);
        pin.ns += 40_000;
        // The turn after a report's last stretch begins to tell its line.
        if out.lines().len() > lines && lines >= 1 {
            rose.push(before);
        }
    }
    let told: Vec<u64> = out.reports().iter().map(|report| report.rises).collect();
    for (told, rose) in told.iter().zip(&rose) {
        assert!(rose - 2 <= *told && told <= rose, "{told} {rose}");
    }
    // A report is of 100 stretches of 8 ms and the 40 us away after each, at 50 us a pulse.
    assert!((16_000..16_200).contains(&(told[1] - told[0])), "{told:?}");
    assert!((16_000..16_200).contains(&(told[2] - told[1])), "{told:?}");
}

/// The chip's count goes round at 65,536, and the meter's does not: with the chip's count at
/// 65,530 when the port is opened, twenty rises are told as twenty, and 150,000 as that.
#[test]
fn the_chip_s_count_may_go_round() {
    let mut pin = Pin {
        counted_from: 65_530,
        ..Pin::few(20, 8_500_000, 10_000_000)
    };
    let mut out = Out::taking(63);
    let reports = told(&mut pin, &mut out, 2, 2_000_000);
    assert_eq!(rises(&reports), [20, 20]);

    // 150,000 pulses, 5 us apart, so that some 1,600 come in each stretch.
    let mut pin = Pin {
        counted_from: 65_530,
        ..Pin::few(150_000, 1_000_000, 5_000)
    };
    let mut out = Out::taking(63);
    let reports = told(&mut pin, &mut out, 2, 2_000_000);
    assert_eq!(rises(&reports), [150_000, 150_000]);
}

/// What the computer sends begins the reports again, and the count goes on: the rises before it
/// are in every report after it.
#[test]
fn what_the_computer_sends_leaves_the_count_as_it_is() {
    // Five pulses in the first report's time, and three more 2.5 s on.
    let first =
        |ns: u64| (8_500_000..58_500_000).contains(&ns) && (ns - 8_500_000) % 10_000_000 < 1_000;
    let then = |ns: u64| {
        (2_500_000_000..2_530_000_000).contains(&ns) && (ns - 2_500_000_000) % 10_000_000 < 1_000
    };
    let mut pin = Pin {
        rose: Box::new(|ns| match ns {
            0..8_500_000 => 0,
            8_500_000..2_500_000_000 => ((ns - 8_500_000) / 10_000_000 + 1).min(5),
            _ => 5 + ((ns - 2_500_000_000) / 10_000_000 + 1).min(3),
        }),
        ..Pin::new(150, move |ns| first(ns) || then(ns))
    };
    let mut out = Out::taking(63);
    let mut meter = Meter::default();
    while out.lines().len() < 3 || !out.got.ends_with(b"\n") {
        meter.turn(&mut pin, &mut out);
        pin.ns += 2_000_000;
    }
    assert!(pin.ns < 2_400_000_000);
    assert!(out.lines()[1].ends_with(" 5\n") && out.lines()[2].ends_with(" 5\n"));
    out.sent = true;
    while out.lines().len() < 6 || !out.got.ends_with(b"\n") {
        meter.turn(&mut pin, &mut out);
        pin.ns += 2_000_000;
    }
    let lines = out.lines();
    assert_eq!(lines[3], format!("{NAME} {WINDOW} {WINDOWS}\n"));
    assert!(
        lines[4].starts_with("p 0 ") && lines[4].ends_with(" l 8\n"),
        "{lines:?}"
    );
    assert!(
        lines[5].starts_with("p 1 ") && lines[5].ends_with(" l 8\n"),
        "{lines:?}"
    );
}
