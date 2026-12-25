//! A simulated well for the pump guard's bench (`docs/pump-guard.md`): a tank, what a town draws
//! from it, a pump, and the controller that keeps the tank filled by its own level sensor. It
//! stands in for the pump's controller on the bench, and it is never connected to a real one.
//!
//! - The tank's level changes by what the pump adds less what the town draws, over its area. An
//!   empty tank leaves demand unmet, and a full one spills; both are counted, not hidden.
//! - The controller starts the pump when the level is at or below one setting and the motor has
//!   rested, and stops it at or above the other. Nothing here takes a command.
//! - It answers the two Modbus reads the pump guard sends, and nothing in it can be written
//!   ([`Well::answer`]).
//!
//! Every number in [`Site::bench`] is made up. The units are SI: metres, cubic metres, seconds.
//!
//! `levels` asks which settings give the fewest pump starts, through CortenForge's co-design
//! seam. It is the crate's `codesign` feature, on unless it is turned off (`Cargo.toml`).

//!
//! [`Controller`] is the well with its serial line a byte at a time, for the guard's Guard off
//! check: the bench's program, and two made to depend on the guard ([`Program`]).

mod controller;
#[cfg(feature = "codesign")]
pub mod levels;
mod modbus;

pub use controller::{Controller, Program};

const DAY_S: f64 = 86_400.0;

/// What a town draws through the day: a flow for each hour, the same every day.
#[derive(Debug, Clone, PartialEq)]
pub struct Demand {
    pub hourly_m3_per_s: [f64; 24],
}

impl Demand {
    /// The flow drawn at `time_s` seconds after a midnight.
    pub fn at(&self, time_s: f64) -> f64 {
        let hour = (time_s.rem_euclid(DAY_S) / 3600.0) as usize;
        self.hourly_m3_per_s[hour.min(23)]
    }

    /// The volume drawn in a day.
    pub fn per_day_m3(&self) -> f64 {
        self.hourly_m3_per_s.iter().sum::<f64>() * 3600.0
    }
}

/// What doesn't change in a run: the tank, the pump and the town.
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub tank_area_m2: f64,
    /// The level at which the tank spills.
    pub tank_height_m: f64,
    pub pump_flow_m3_per_s: f64,
    /// How long the motor must stay stopped before it starts again.
    pub rest_s: f64,
    pub demand: Demand,
}

impl Site {
    /// The bench's site. Every number is made up: a tank of 50 m² and 6 m, a pump of 10 L/s, a
    /// motor that rests 15 minutes, and a town drawing just under 4 L/s on average, least at night and most
    /// in the morning and the evening.
    pub fn bench() -> Site {
        let litres_per_s = [
            1.5, 1.5, 1.5, 1.5, 2.0, 3.5, 6.0, 7.0, 6.0, 4.5, 4.0, 4.0, 4.5, 4.0, 3.5, 3.5, 4.5,
            6.0, 7.0, 6.5, 5.0, 3.5, 2.5, 2.0,
        ];
        Site {
            tank_area_m2: 50.0,
            tank_height_m: 6.0,
            pump_flow_m3_per_s: 0.010,
            rest_s: 900.0,
            demand: Demand {
                hourly_m3_per_s: litres_per_s.map(|l| l / 1000.0),
            },
        }
    }
}

/// The controller's two settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// The pump starts when the level is at or below this.
    pub on_below_m: f64,
    /// The pump stops when the level is at or above this.
    pub off_above_m: f64,
}

impl Levels {
    /// The bench's settings: what `levels::PatternSearch` finds for `levels::FewestStarts`'s
    /// bench question from 3 m and 5 m, one start a day. A test runs the search again, and
    /// another shows that the widest band the limits allow does as well.
    pub fn bench() -> Levels {
        Levels {
            on_below_m: 2.125,
            off_above_m: 5.75,
        }
    }
}

/// What a run added up to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tally {
    pub starts: u32,
    pub pumped_m3: f64,
    /// What the town drew and got.
    pub served_m3: f64,
    /// What the town drew from an empty tank, and didn't get.
    pub unmet_m3: f64,
    pub spilled_m3: f64,
    pub lowest_m: f64,
    pub highest_m: f64,
    /// The shortest the motor stayed stopped between a stop and the start after it.
    pub shortest_rest_s: Option<f64>,
}

impl Tally {
    /// Nothing counted yet, with the tank at `level_m`.
    fn at(level_m: f64) -> Tally {
        Tally {
            starts: 0,
            pumped_m3: 0.0,
            served_m3: 0.0,
            unmet_m3: 0.0,
            spilled_m3: 0.0,
            lowest_m: level_m,
            highest_m: level_m,
            shortest_rest_s: None,
        }
    }
}

/// The well at a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Well {
    site: Site,
    levels: Levels,
    time_s: f64,
    level_m: f64,
    running: bool,
    /// How long since the motor last stopped; before its first start, as long as it likes.
    since_stop_s: f64,
    tally: Tally,
}

impl Well {
    /// A well at midnight with the tank at `level_m`, and the pump stopped and rested.
    pub fn new(site: Site, levels: Levels, level_m: f64) -> Well {
        Well {
            site,
            levels,
            time_s: 0.0,
            level_m,
            running: false,
            since_stop_s: f64::INFINITY,
            tally: Tally::at(level_m),
        }
    }

    pub fn level_m(&self) -> f64 {
        self.level_m
    }

    pub fn pump_running(&self) -> bool {
        self.running
    }

    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    pub fn tally(&self) -> Tally {
        self.tally
    }

    /// Starts the tally again from this moment.
    pub fn forget_tally(&mut self) {
        self.tally = Tally::at(self.level_m);
    }

    /// One step of `dt_s` seconds: the controller decides, and then the tank fills or drains at
    /// the flows of the step's start.
    pub fn step(&mut self, dt_s: f64) {
        self.decide();
        self.coast(dt_s);
    }

    /// Stops the pump if it runs, as the controller does at its upper setting: the motor's rest
    /// begins.
    pub fn switch_off(&mut self) {
        if self.running {
            self.running = false;
            self.since_stop_s = 0.0;
        }
    }

    /// The controller's decision: stop at or above the upper setting; start at or below the
    /// lower one, once the motor has rested.
    fn decide(&mut self) {
        if self.running && self.level_m >= self.levels.off_above_m {
            self.switch_off();
        } else if !self.running
            && self.level_m <= self.levels.on_below_m
            && self.since_stop_s >= self.site.rest_s
        {
            self.running = true;
            self.tally.starts += 1;
            if self.since_stop_s.is_finite() {
                let shortest = self.tally.shortest_rest_s.unwrap_or(f64::INFINITY);
                self.tally.shortest_rest_s = Some(shortest.min(self.since_stop_s));
            }
        }
    }

    /// `dt_s` seconds in which the controller decides nothing: the tank fills or drains with the
    /// pump as it is.
    pub fn coast(&mut self, dt_s: f64) {
        let pumped = if self.running {
            self.site.pump_flow_m3_per_s * dt_s
        } else {
            0.0
        };
        let drawn = self.site.demand.at(self.time_s) * dt_s;
        let full = self.site.tank_area_m2 * self.site.tank_height_m;
        let mut volume = self.level_m * self.site.tank_area_m2 + pumped - drawn;
        let unmet = (-volume).max(0.0);
        volume += unmet;
        let spilled = (volume - full).max(0.0);
        volume -= spilled;

        self.level_m = volume / self.site.tank_area_m2;
        self.time_s += dt_s;
        self.since_stop_s += dt_s;
        self.tally.pumped_m3 += pumped;
        self.tally.served_m3 += drawn - unmet;
        self.tally.unmet_m3 += unmet;
        self.tally.spilled_m3 += spilled;
        self.tally.lowest_m = self.tally.lowest_m.min(self.level_m);
        self.tally.highest_m = self.tally.highest_m.max(self.level_m);
    }

    /// `seconds` steps of one second each.
    pub fn run(&mut self, seconds: u32) {
        for _ in 0..seconds {
            self.step(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BENCH: Levels = Levels {
        on_below_m: 3.0,
        off_above_m: 5.0,
    };
    const DAY: u32 = 86_400;

    /// The made-up town draws 343.8 m³ a day, just under 4 L/s on average, never more than the pump
    /// gives,
    /// and its day begins again at midnight.
    #[test]
    fn the_bench_s_town_draws_less_than_its_pump_gives() {
        let site = Site::bench();
        assert!((site.demand.per_day_m3() - 343.8).abs() < 1e-9);
        let most = site
            .demand
            .hourly_m3_per_s
            .iter()
            .copied()
            .fold(0.0, f64::max);
        assert_eq!(most, 0.007);
        assert!(most < site.pump_flow_m3_per_s);
        assert_eq!(site.demand.at(0.0), 0.0015);
        assert_eq!(site.demand.at(7.0 * 3600.0), 0.007);
        assert_eq!(site.demand.at(8.0 * 3600.0 - 1.0), 0.007);
        assert_eq!(site.demand.at(23.0 * 3600.0 + 3599.0), 0.002);
        assert_eq!(site.demand.at(DAY_S + 7.0 * 3600.0), 0.007);
        assert_eq!(site.demand.at(-1.0), 0.002);
    }

    /// With nothing asking it anything, the controller keeps the tank between its two settings
    /// for a week, to within what one second's flow moves the level, and neither spills nor runs
    /// dry.
    #[test]
    fn the_controller_keeps_the_tank_between_its_levels_by_itself() {
        let mut well = Well::new(Site::bench(), BENCH, 4.0);
        well.run(7 * DAY);
        let tally = well.tally();
        let a_second_s_rise = 0.010 / 50.0;
        assert!(
            tally.lowest_m > BENCH.on_below_m - a_second_s_rise,
            "{tally:?}"
        );
        assert!(
            tally.highest_m < BENCH.off_above_m + a_second_s_rise,
            "{tally:?}"
        );
        assert!(tally.lowest_m < BENCH.on_below_m && tally.highest_m >= BENCH.off_above_m);
        assert_eq!((tally.spilled_m3, tally.unmet_m3), (0.0, 0.0));
        assert!(tally.starts >= 7, "{tally:?}");
        assert!((tally.served_m3 - 7.0 * 343.8).abs() < 1e-6, "{tally:?}");
    }

    /// The tank holds what was pumped less what was served and what spilled: on the bench's site,
    /// and on one whose tank both spills and runs dry.
    #[test]
    fn the_tank_holds_what_came_in_less_what_went_out() {
        let harsh = Site {
            tank_height_m: 1.0,
            pump_flow_m3_per_s: 0.004,
            ..Site::bench()
        };
        let wide = Levels {
            on_below_m: 0.2,
            off_above_m: 2.0,
        };
        for (site, levels, extremes) in [(Site::bench(), BENCH, false), (harsh, wide, true)] {
            let (area, height) = (site.tank_area_m2, site.tank_height_m);
            let mut well = Well::new(site, levels, 0.5);
            well.run(3 * DAY);
            let tally = well.tally();
            let held = (well.level_m() - 0.5) * area;
            let balance = tally.pumped_m3 - tally.served_m3 - tally.spilled_m3;
            assert!((held - balance).abs() < 1e-6, "{held} {tally:?}");
            assert_eq!(
                tally.spilled_m3 > 0.0 && tally.unmet_m3 > 0.0,
                extremes,
                "{tally:?}"
            );
            assert!(
                tally.lowest_m >= 0.0 && tally.highest_m <= height,
                "{tally:?}"
            );
        }
    }

    /// The motor rests: with settings so close that the tank falls back to the lower one in under
    /// the rest time, each start still waits it out, and the level goes below the setting
    /// meanwhile. With the bench's settings the rest is never what holds a start back.
    #[test]
    fn the_motor_rests_before_it_starts_again() {
        let close = Levels {
            on_below_m: 3.0,
            off_above_m: 3.01,
        };
        let mut well = Well::new(Site::bench(), close, 3.0);
        well.run(DAY);
        let tally = well.tally();
        assert_eq!(tally.shortest_rest_s, Some(900.0), "{tally:?}");
        assert!(tally.starts > 20, "{tally:?}");
        assert!(tally.lowest_m < 2.95, "{tally:?}");

        let mut well = Well::new(Site::bench(), BENCH, 4.0);
        well.run(7 * DAY);
        assert!(well.tally().shortest_rest_s.unwrap() > 900.0);
    }

    /// A site whose numbers come out exact: the tank rises or falls half a metre a second. The
    /// pump starts with the level at the lower setting and not above it, stops with it at the
    /// upper, and starts again only when the motor has rested its whole time, two seconds here
    /// and three there.
    #[test]
    fn a_level_at_a_setting_counts_and_so_does_the_last_second_of_rest() {
        let site = |rest_s| Site {
            tank_area_m2: 1.0,
            tank_height_m: 10.0,
            pump_flow_m3_per_s: 1.0,
            rest_s,
            demand: Demand {
                hourly_m3_per_s: [0.5; 24],
            },
        };
        let levels = Levels {
            on_below_m: 1.0,
            off_above_m: 2.0,
        };
        let trace = |rest_s, steps| {
            let mut well = Well::new(site(rest_s), levels, 1.5);
            let seen: Vec<(f64, bool)> = (0..steps)
                .map(|_| {
                    well.step(1.0);
                    (well.level_m(), well.pump_running())
                })
                .collect();
            (seen, well.tally())
        };
        let (seen, tally) = trace(2.0, 4);
        assert_eq!(seen, [(1.0, false), (1.5, true), (2.0, true), (1.5, false)]);
        assert_eq!((tally.starts, tally.shortest_rest_s), (1, None));
        let (seen, tally) = trace(2.0, 6);
        assert_eq!(seen[4..], [(1.0, false), (1.5, true)]);
        assert_eq!((tally.starts, tally.shortest_rest_s), (2, Some(2.0)));
        let (seen, tally) = trace(3.0, 7);
        assert_eq!(seen[4..], [(1.0, false), (0.5, false), (1.0, true)]);
        assert_eq!((tally.starts, tally.shortest_rest_s), (2, Some(3.0)));
    }

    /// A start and a stop, a step at a time: the pump starts at the lower setting, not above it,
    /// runs until the upper one, and each start is counted once.
    #[test]
    fn the_pump_starts_at_the_lower_level_and_stops_at_the_upper() {
        let mut well = Well::new(Site::bench(), BENCH, 3.0001);
        assert_eq!(well.time_s(), 0.0);
        well.step(1.0);
        assert_eq!(well.time_s(), 1.0);
        assert!(!well.pump_running());
        assert_eq!(well.tally().starts, 0);
        // The tank falls to 3 m within the minute, and fills to 5 m within six hours.
        let fell = (0..60).find(|_| {
            well.step(1.0);
            well.level_m() <= 3.0
        });
        assert!(fell.is_some() && !well.pump_running());
        well.step(1.0);
        assert!(well.pump_running());
        assert_eq!(well.tally().starts, 1);
        let filled = (0..6 * 3600).find(|_| {
            well.step(1.0);
            assert!(well.pump_running());
            well.level_m() >= 5.0
        });
        assert!(filled.is_some());
        well.step(1.0);
        assert!(!well.pump_running());
        assert_eq!(well.tally().starts, 1);
    }
}
