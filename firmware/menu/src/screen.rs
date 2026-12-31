//! What the person sees: a page of characters, sent to a terminal a few bytes at a time. Only what
//! changed is sent, and a turn sends no more than it is let, so a slow line holds up nothing.

pub const WIDTH: usize = 60;
pub const HEIGHT: usize = 24;

/// Where the bytes go.
pub trait Out {
    fn put(&mut self, byte: u8);

    /// How many bytes it takes now without waiting.
    fn room(&self) -> usize {
        usize::MAX
    }
}

pub struct Screen {
    want: [[u8; WIDTH]; HEIGHT],
    /// What the terminal has, as far as was sent. 0 is a cell not sent yet.
    there: [[u8; WIDTH]; HEIGHT],
    /// Where to look next, counted along the rows.
    at: usize,
    /// Where the terminal's cursor is, if that is known.
    cursor: Option<usize>,
}

/// The most bytes one cell takes: a cursor's move, `ESC [ 24 ; 60 H`, and the character.
pub const CELL: usize = 9;

impl Screen {
    pub const fn new() -> Self {
        Self {
            want: [[b' '; WIDTH]; HEIGHT],
            there: [[0; WIDTH]; HEIGHT],
            at: 0,
            cursor: None,
        }
    }

    pub fn clear(&mut self) {
        self.want = [[b' '; WIDTH]; HEIGHT];
    }

    /// Writes `text` on a row, from a column on. What doesn't fit is left out, and a byte that is
    /// no printing character shows as `?`, so nothing written here moves the cursor.
    pub fn text(&mut self, row: usize, column: usize, text: &[u8]) {
        let Some(cells) = self.want.get_mut(row).and_then(|row| row.get_mut(column..)) else {
            return;
        };
        for (cell, byte) in cells.iter_mut().zip(text) {
            let shows = byte.is_ascii_graphic() || *byte == b' ';
            *cell = if shows { *byte } else { b'?' };
        }
    }

    pub fn fill(&mut self, row: usize, byte: u8) {
        self.text(row, 0, &[byte; WIDTH]);
    }

    /// A bar of 22 columns with a mark where `at` is between `low` and `high`.
    pub fn bar(&mut self, row: usize, column: usize, at: i32, low: i32, high: i32) {
        const CELLS: i64 = 20;
        let mut bar = [b'-'; 22];
        let span = (i64::from(high) - i64::from(low)).max(1);
        let along = (i64::from(at) - i64::from(low)).clamp(0, span) * (CELLS - 1) / span;
        for (index, cell) in (0..).zip(bar.iter_mut()) {
            *cell = match index {
                0 | 21 => b'|',
                _ if index == along + 1 => b'#',
                _ => b'-',
            };
        }
        self.text(row, column, &bar);
    }

    /// A whole number, ending at column `column + 9`.
    pub fn count(&mut self, row: usize, column: usize, number: u32) {
        let mut text = [b' '; 10];
        let mut rest = number;
        for cell in text.iter_mut().rev() {
            *cell = b'0' + u8::try_from(rest % 10).unwrap_or(0);
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        self.text(row, column, &text);
    }

    /// A number of tenths, written as a decimal, ending at column `column + 9`.
    pub fn number(&mut self, row: usize, column: usize, tenths: i32) {
        let mut text = [b' '; 13];
        let mut rest = tenths.unsigned_abs();
        let mut end = text.len();
        let mut put = |byte: u8| {
            end = end.saturating_sub(1);
            if let Some(cell) = text.get_mut(end) {
                *cell = byte;
            }
        };
        let digit = |rest: u32| b'0' + u8::try_from(rest % 10).unwrap_or(0);
        put(digit(rest));
        put(b'.');
        rest /= 10;
        loop {
            put(digit(rest));
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        if tenths < 0 {
            put(b'-');
        }
        self.text(row, column, text.get(3..).unwrap_or(&[]));
    }

    /// Sends what has changed, `most` bytes at the most. Says whether anything is left to send.
    pub fn send(&mut self, out: &mut impl Out, most: usize) -> bool {
        let mut room = most;
        for _ in 0..WIDTH * HEIGHT {
            let (row, column) = (self.at / WIDTH, self.at % WIDTH);
            let cells = (
                self.want.get(row).and_then(|row| row.get(column)),
                self.there.get_mut(row).and_then(|row| row.get_mut(column)),
            );
            if let (Some(want), Some(there)) = cells
                && want != there
            {
                if room < CELL {
                    return true;
                }
                if self.cursor != Some(self.at) {
                    room -= go(out, row, column);
                }
                out.put(*want);
                room -= 1;
                *there = *want;
                // Past a row's end the cursor is where the terminal puts it.
                self.cursor = (column + 1 < WIDTH).then_some(self.at + 1);
            }
            self.at = (self.at + 1) % (WIDTH * HEIGHT);
        }
        false
    }

    /// The page as it is wanted, for the tests.
    pub fn rows(&self) -> &[[u8; WIDTH]; HEIGHT] {
        &self.want
    }
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

/// Moves the cursor, and says how many bytes that took.
fn go(out: &mut impl Out, row: usize, column: usize) -> usize {
    let mut sent = 0;
    let mut put = |byte: u8| {
        out.put(byte);
        sent += 1;
    };
    put(0x1b);
    put(b'[');
    for (place, end) in [(row + 1, b';'), (column + 1, b'H')] {
        let digit = |of: usize| b'0' + u8::try_from(of % 10).unwrap_or(0);
        if place >= 10 {
            put(digit(place / 10));
        }
        put(digit(place));
        put(end);
    }
    sent
}
