//! The table, the person on it and the judge, going on together. A brain is not here: whoever has
//! the other end of the dock gives a message each turn, and gets the answer.

use tentzhen_dock::Message;

use crate::body::{Body, Make, TICK};
use crate::judge::Judge;
use crate::table::{STEP, Table};

pub struct Room {
    /// In milliseconds.
    pub now: i64,
    pub table: Table,
    pub body: Body,
    pub judge: Judge,
}

impl Room {
    pub fn new(make: Make, number: u32) -> Self {
        Self {
            now: 0,
            table: Table::new(number),
            body: Body::new(make),
            judge: Judge::new(),
        }
    }

    /// Goes on for a step.
    pub fn step(&mut self) {
        self.now += i64::from(STEP);
        if self.now % i64::from(TICK) == 0 {
            self.body.tick(self.table.warm());
        }
        self.table.step(&mut self.body);
        self.judge.look(&self.table, &self.body);
    }

    /// Goes on for this many milliseconds, and then the table hears a message if there is one.
    pub fn turn(&mut self, for_ms: i32, message: Option<&Message>) -> Option<Message> {
        for _ in 0..for_ms / STEP {
            self.step();
        }
        self.table.hear(&self.body, message?)
    }
}
