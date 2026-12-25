//! Which of the controller's settings give the fewest pump starts, while the tank keeps a reserve
//! and never spills: a question put through CortenForge's co-design seam (`cortenforge` 0.10.0,
//! `sim::codesign`), to see what the seam does with a simulation that has an on-off pump in it.
//!
//! [`FewestStarts`] is the question, as the seam's `ScalarObjective`: two parameters, the lower
//! and the upper setting, and a loss, the starts in a day. The loss is flat almost everywhere, and
//! steps where a setting change adds or drops a start. [`PatternSearch`] is an optimizer for the
//! seam's `DesignOptimizer` that needs no slope: it tries a step each way along each parameter,
//! moves to the best if it is better, and halves the step if none is.

use std::cmp::Ordering;

use cortenforge::sim::codesign::{
    CandidateEvaluation, DesignOptimizer, InfeasibleDesign, OptError, ProblemSpec, ScalarObjective,
};

use crate::{Levels, Site, Tally, Well};

const DAY: u32 = 86_400;

/// The question: the starts in a day, for settings that keep `reserve_m` in the tank, spill
/// nothing and leave no demand unmet.
#[derive(Debug, Clone, PartialEq)]
pub struct FewestStarts {
    pub site: Site,
    /// The level the tank must not fall below: water kept back, as for a fire.
    pub reserve_m: f64,
    /// How many days are counted, after one day to settle.
    pub days: u32,
}

impl FewestStarts {
    /// The bench's question: its site, a reserve of 2 m, which is made up, and a week counted.
    pub fn bench() -> FewestStarts {
        FewestStarts {
            site: Site::bench(),
            reserve_m: 2.0,
            days: 7,
        }
    }

    /// What a run with `levels` adds up to, from a tank half way between them at midnight: a day
    /// to settle, then the days counted. Settings that break a condition are infeasible.
    pub fn tally(&self, levels: Levels) -> Result<Tally, InfeasibleDesign> {
        // A setting that is not a number compares as nothing, and is refused here too.
        if levels.on_below_m.partial_cmp(&levels.off_above_m) != Some(Ordering::Less) {
            return Err(InfeasibleDesign::new(
                "the lower setting is not below the upper",
            ));
        }
        let middle = (levels.on_below_m + levels.off_above_m) / 2.0;
        let mut well = Well::new(self.site.clone(), levels, middle);
        well.run(DAY);
        well.forget_tally();
        well.run(self.days * DAY);
        let tally = well.tally();
        if tally.unmet_m3 > 0.0 {
            return Err(InfeasibleDesign::new("the tank ran dry"));
        }
        if tally.spilled_m3 > 0.0 {
            return Err(InfeasibleDesign::new("the tank spilled"));
        }
        if tally.lowest_m < self.reserve_m {
            return Err(InfeasibleDesign::new("the tank fell below its reserve"));
        }
        Ok(tally)
    }
}

impl ScalarObjective for FewestStarts {
    fn n_params(&self) -> usize {
        2
    }

    fn try_evaluate_loss(&self, params: &[f64]) -> Result<f64, InfeasibleDesign> {
        let &[on_below_m, off_above_m] = params else {
            return Err(InfeasibleDesign::new("two settings are wanted"));
        };
        let tally = self.tally(Levels {
            on_below_m,
            off_above_m,
        })?;
        Ok(f64::from(tally.starts) / f64::from(self.days))
    }

    fn lower_bounds(&self) -> Option<Vec<f64>> {
        Some(vec![0.0, 0.0])
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        Some(vec![self.site.tank_height_m; 2])
    }

    fn loss_lower_bound(&self) -> Option<f64> {
        Some(0.0)
    }
}

/// A search that needs no slope, for the seam's `DesignOptimizer`: from where it is, it asks for
/// a step each way along each parameter, kept inside the bounds; it moves to the best of them if
/// that is better than where it is, and halves the step if none is; and it stops once the step is
/// smaller than `smallest_step`. An infeasible point counts as worse than any feasible one.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternSearch {
    first_step: f64,
    smallest_step: f64,
    state: Option<State>,
}

#[derive(Debug, Clone, PartialEq)]
struct State {
    lower: Vec<f64>,
    upper: Vec<f64>,
    at: Vec<f64>,
    /// The loss where it is: none before that is scored, infinite if it is infeasible.
    loss: Option<f64>,
    step: f64,
    asked: usize,
}

impl PatternSearch {
    pub fn new(first_step: f64, smallest_step: f64) -> PatternSearch {
        PatternSearch {
            first_step,
            smallest_step,
            state: None,
        }
    }
}

impl State {
    /// A step each way along each parameter, inside the bounds, leaving out any that the bounds
    /// bring back to where it is.
    fn around(&self) -> Vec<Vec<f64>> {
        let mut out = Vec::new();
        for i in 0..self.at.len() {
            for way in [-1.0, 1.0] {
                let mut point = self.at.clone();
                point[i] = (point[i] + way * self.step).clamp(self.lower[i], self.upper[i]);
                if point != self.at {
                    out.push(point);
                }
            }
        }
        out
    }
}

impl DesignOptimizer for PatternSearch {
    fn name(&self) -> &str {
        "pattern-search"
    }

    fn needs_gradient(&self) -> bool {
        false
    }

    fn init(&mut self, spec: &ProblemSpec) -> Result<(), OptError> {
        let steps_are_right = self.smallest_step > 0.0
            && self.smallest_step <= self.first_step
            && self.first_step.is_finite();
        if !steps_are_right {
            return Err(OptError::InvalidConfig {
                message: format!(
                    "pattern-search wants 0 < smallest_step <= first_step, both finite, got {} and {}",
                    self.smallest_step, self.first_step
                ),
            });
        }
        let n = spec.n_params;
        self.state = Some(State {
            lower: spec
                .lower_bounds
                .clone()
                .unwrap_or(vec![f64::NEG_INFINITY; n]),
            upper: spec.upper_bounds.clone().unwrap_or(vec![f64::INFINITY; n]),
            at: spec.initial_params.clone(),
            loss: None,
            step: self.first_step,
            asked: 0,
        });
        Ok(())
    }

    fn ask(&mut self) -> Vec<Vec<f64>> {
        let Some(state) = &mut self.state else {
            return Vec::new();
        };
        let asked = if state.loss.is_none() {
            vec![state.at.clone()]
        } else if state.step >= self.smallest_step {
            state.around()
        } else {
            Vec::new()
        };
        state.asked = asked.len();
        asked
    }

    fn tell(&mut self, evaluations: &[CandidateEvaluation]) -> Result<(), OptError> {
        let state = self.state.as_mut().ok_or(OptError::NotInitialized)?;
        if evaluations.len() != state.asked {
            return Err(OptError::EvaluationCountMismatch {
                expected: state.asked,
                actual: evaluations.len(),
            });
        }
        let loss = |e: &CandidateEvaluation| e.outcome.as_ref().map_or(f64::INFINITY, |p| p.loss);
        let Some(best) = evaluations
            .iter()
            .min_by(|a, b| loss(a).total_cmp(&loss(b)))
        else {
            return Ok(());
        };
        match state.loss {
            None => state.loss = Some(loss(best)),
            Some(here) if loss(best) < here => {
                state.at = best.params.clone();
                state.loss = Some(loss(best));
            }
            Some(_) => state.step /= 2.0,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Demand;
    use cortenforge::sim::codesign::{
        AdamDesignOptimizer, EvaluatedPoint, FdConfig, FdGradientDescent, RunConfig, StopReason,
        optimize_scalar_with,
    };
    use std::sync::Mutex;

    fn levels(on_below_m: f64, off_above_m: f64) -> Levels {
        Levels {
            on_below_m,
            off_above_m,
        }
    }

    /// The loss is the starts counted over the days counted: 14 in the bench's week from 3 m and
    /// 5 m, so 2 a day. The seam is told there are two settings, each from the tank's floor to
    /// its top, and that no loss is below 0.
    #[test]
    fn the_loss_is_the_starts_in_a_day() {
        let question = FewestStarts::bench();
        assert_eq!(question.tally(levels(3.0, 5.0)).unwrap().starts, 14);
        assert_eq!(question.try_evaluate_loss(&[3.0, 5.0]), Ok(2.0));
        let three_days = FewestStarts {
            days: 3,
            ..FewestStarts::bench()
        };
        assert_eq!(three_days.tally(levels(3.0, 5.0)).unwrap().starts, 6);
        // With no town the tank stays where the run begins, half way between the settings, and a
        // tank exactly at its reserve keeps it.
        let no_town = FewestStarts {
            site: Site {
                demand: Demand {
                    hourly_m3_per_s: [0.0; 24],
                },
                ..Site::bench()
            },
            ..FewestStarts::bench()
        };
        let still = no_town.tally(levels(1.0, 3.0)).unwrap();
        assert_eq!(
            (still.starts, still.lowest_m, still.highest_m),
            (0, 2.0, 2.0)
        );
        assert_eq!(question.n_params(), 2);
        assert_eq!(question.lower_bounds(), Some(vec![0.0, 0.0]));
        assert_eq!(question.upper_bounds(), Some(vec![6.0, 6.0]));
        assert_eq!(question.loss_lower_bound(), Some(0.0));
    }

    /// Each condition, broken by settings that keep the others, with the reason given; and
    /// settings just inside each are taken.
    #[test]
    fn settings_that_break_a_condition_are_infeasible() {
        let question = FewestStarts::bench();
        let weak_pump = FewestStarts {
            site: Site {
                pump_flow_m3_per_s: 0.003,
                ..Site::bench()
            },
            reserve_m: 0.0,
            days: 7,
        };
        let no_band = "the lower setting is not below the upper";
        let cases: [(&FewestStarts, &[f64], &str); 8] = [
            (&question, &[5.0, 3.0], no_band),
            (&question, &[4.0, 4.0], no_band),
            (&question, &[f64::NAN, 5.0], no_band),
            (&question, &[3.0, f64::NAN], no_band),
            (&question, &[1.9, 5.0], "the tank fell below its reserve"),
            (&question, &[3.0, 6.0], "the tank spilled"),
            (&weak_pump, &[0.5, 2.0], "the tank ran dry"),
            (&question, &[3.0, 5.0, 1.0], "two settings are wanted"),
        ];
        for (question, params, reason) in cases {
            let refused = question.try_evaluate_loss(params).unwrap_err();
            assert_eq!(refused.reason, reason, "{params:?}");
        }
        for params in [[2.1, 5.0], [3.0, 5.99], [3.99, 4.0]] {
            assert!(question.try_evaluate_loss(&params).is_ok(), "{params:?}");
        }
        assert!(weak_pump.try_evaluate_loss(&[0.5, 2.0]).is_err());
    }

    /// The bench's settings are what the search finds for the bench's question, from 3 m and 5 m,
    /// with steps from 1 m down to 1 cm, through CortenForge's driver: one start a day where the
    /// start had two. This holds the settings to the search, as it ran when they were taken from
    /// it. It is what this search found, not the fewest there can be.
    #[test]
    fn the_bench_s_levels_are_what_the_search_finds() {
        let question = FewestStarts::bench();
        let mut search = PatternSearch::new(1.0, 0.01);
        let found =
            optimize_scalar_with(&question, &[3.0, 5.0], &mut search, &RunConfig::default())
                .unwrap();
        let bench = Levels::bench();
        assert_eq!(found.params, [bench.on_below_m, bench.off_above_m]);
        assert_eq!(found.params, [2.125, 5.75]);
        assert_eq!(found.loss, 1.0);
        assert_eq!((found.evals, found.iters), (49, 13));
        assert_eq!(found.stop_reason, StopReason::OptimizerStopped);
        let tally = question.tally(bench).unwrap();
        assert_eq!(tally.starts, 7);
        assert!(tally.lowest_m >= 2.0 && tally.highest_m < 6.0, "{tally:?}");
    }

    /// The search was not needed to get one start a day: the fewest starts are had by the widest
    /// band, and the widest the reserve and the tank's top allow, to a centimetre, does as well.
    #[test]
    fn the_widest_band_does_as_well_as_the_search() {
        let question = FewestStarts::bench();
        assert_eq!(question.try_evaluate_loss(&[2.01, 5.99]), Ok(1.0));
        let bench = Levels::bench();
        let found = [bench.on_below_m, bench.off_above_m];
        assert_eq!(question.try_evaluate_loss(&found), Ok(1.0));
    }

    /// A point asked about, and the loss there.
    type Asked = (Vec<f64>, Result<f64, InfeasibleDesign>);

    /// A question that keeps each point it is asked about.
    struct Kept<'a> {
        question: &'a FewestStarts,
        asked: Mutex<Vec<Asked>>,
    }

    impl ScalarObjective for Kept<'_> {
        fn n_params(&self) -> usize {
            self.question.n_params()
        }
        fn try_evaluate_loss(&self, params: &[f64]) -> Result<f64, InfeasibleDesign> {
            let loss = self.question.try_evaluate_loss(params);
            self.asked
                .lock()
                .unwrap()
                .push((params.to_vec(), loss.clone()));
            loss
        }
        fn lower_bounds(&self) -> Option<Vec<f64>> {
            self.question.lower_bounds()
        }
        fn upper_bounds(&self) -> Option<Vec<f64>> {
            self.question.upper_bounds()
        }
        fn loss_lower_bound(&self) -> Option<f64> {
            self.question.loss_lower_bound()
        }
    }

    /// CortenForge 0.10.0's own optimizer for a loss that gives no gradient, `FdGradientDescent`,
    /// as it comes: in ten rounds it runs the well fifty times, every run within a ten-thousandth
    /// of a metre of where it began and every one with the same two starts a day, and it ends
    /// where it began. Its result has no slope in it to read.
    #[test]
    fn cortenforge_s_own_search_ends_where_it_began_as_it_comes() {
        let question = FewestStarts::bench();
        let kept = Kept {
            question: &question,
            asked: Mutex::new(Vec::new()),
        };
        let mut fd = FdGradientDescent::new(FdConfig::default()).unwrap();
        let cfg = RunConfig::default().with_max_iters(10);
        let found = optimize_scalar_with(&kept, &[3.0, 5.0], &mut fd, &cfg).unwrap();
        assert_eq!((found.params, found.loss), (vec![3.0, 5.0], 2.0));
        assert_eq!((found.iters, found.evals), (10, 50));
        assert_eq!(found.stop_reason, StopReason::MaxIters);
        assert!(found.final_grad_inf.is_nan());

        let asked = kept.asked.into_inner().unwrap();
        assert_eq!(asked.len(), 50);
        let mut moved = 0;
        for (params, loss) in &asked {
            assert_eq!(*loss, Ok(2.0), "{params:?}");
            let from = (params[0] - 3.0).abs().max((params[1] - 5.0).abs());
            assert!(from < 1e-4, "{params:?}");
            moved += usize::from(from > 0.0);
        }
        assert_eq!(moved, 40);

        // Its other optimizer wants a gradient, which this question has none of.
        let mut adam = AdamDesignOptimizer::with_lr(0.1).unwrap();
        let refused = optimize_scalar_with(&question, &[3.0, 5.0], &mut adam, &cfg).unwrap_err();
        assert!(
            matches!(refused, OptError::GradientRequired { .. }),
            "{refused}"
        );
    }

    /// The same optimizer with its `fd_step` at 0.25, a quarter of each setting, does find
    /// settings with one start a day.
    #[test]
    fn cortenforge_s_own_search_finds_one_start_a_day_with_a_wider_step() {
        let question = FewestStarts::bench();
        let mut fd = FdGradientDescent::with_lr_and_step(0.05, 0.25).unwrap();
        let found =
            optimize_scalar_with(&question, &[3.0, 5.0], &mut fd, &RunConfig::default()).unwrap();
        assert_eq!(found.loss, 1.0);
        assert_eq!(question.try_evaluate_loss(&found.params), Ok(1.0));
    }

    /// A bowl with its lowest point at (1, -2), in a box, feasible only where `feasible` says.
    struct Bowl {
        upper: [f64; 2],
        feasible: fn(&[f64]) -> bool,
    }

    impl ScalarObjective for Bowl {
        fn n_params(&self) -> usize {
            2
        }
        fn try_evaluate_loss(&self, p: &[f64]) -> Result<f64, InfeasibleDesign> {
            if (self.feasible)(p) {
                Ok((p[0] - 1.0).powi(2) + (p[1] + 2.0).powi(2))
            } else {
                Err(InfeasibleDesign::new("outside"))
            }
        }
        fn lower_bounds(&self) -> Option<Vec<f64>> {
            Some(vec![-4.0, -4.0])
        }
        fn upper_bounds(&self) -> Option<Vec<f64>> {
            Some(self.upper.to_vec())
        }
        fn loss_lower_bound(&self) -> Option<f64> {
            None
        }
    }

    fn search(bowl: &Bowl, from: [f64; 2]) -> Vec<f64> {
        let mut search = PatternSearch::new(1.0, 0.001);
        let found = optimize_scalar_with(bowl, &from, &mut search, &RunConfig::default()).unwrap();
        assert_eq!(found.stop_reason, StopReason::OptimizerStopped);
        found.params
    }

    /// On a bowl the search ends within its smallest step of the lowest point; where a bound cuts
    /// the lowest point off, on the bound; and from an infeasible start it finds its way in, and
    /// stays out of what is infeasible.
    #[test]
    fn the_search_finds_a_bowl_s_lowest_point() {
        let open = Bowl {
            upper: [4.0, 4.0],
            feasible: |_| true,
        };
        let found = search(&open, [0.3, 0.3]);
        assert!(
            (found[0] - 1.0).abs() <= 0.001 && (found[1] + 2.0).abs() <= 0.001,
            "{found:?}"
        );

        let cut = Bowl {
            upper: [0.5, 4.0],
            feasible: |_| true,
        };
        let found = search(&cut, [0.3, 0.3]);
        assert_eq!(found[0], 0.5);
        assert!((found[1] + 2.0).abs() <= 0.001, "{found:?}");

        let fenced = Bowl {
            upper: [4.0, 4.0],
            feasible: |p| p[0] >= 1.5,
        };
        let found = search(&fenced, [0.7, 0.3]);
        assert!((1.5..=1.501).contains(&found[0]), "{found:?}");
        assert!((found[1] + 2.0).abs() <= 0.001, "{found:?}");
    }

    /// On a loss that is the same everywhere the search stays where it began, halves its step
    /// from 1 down past 0.01, seven sizes, and stops: the start and four points at each size.
    #[test]
    fn the_search_stops_where_no_step_is_better() {
        struct Flat;
        impl ScalarObjective for Flat {
            fn n_params(&self) -> usize {
                2
            }
            fn try_evaluate_loss(&self, _: &[f64]) -> Result<f64, InfeasibleDesign> {
                Ok(3.0)
            }
            fn loss_lower_bound(&self) -> Option<f64> {
                None
            }
        }
        let mut search = PatternSearch::new(1.0, 0.01);
        let found =
            optimize_scalar_with(&Flat, &[0.5, -0.5], &mut search, &RunConfig::default()).unwrap();
        assert_eq!(found.params, [0.5, -0.5]);
        assert_eq!(found.evals, 1 + 4 * 7);
        assert_eq!(found.stop_reason, StopReason::OptimizerStopped);
    }

    /// What the seam asks of an optimizer: steps that are not right are refused when a run
    /// begins; before a run begins it asks for nothing and takes nothing; and it takes as many
    /// results as it asked for, no more and no fewer.
    #[test]
    fn the_search_keeps_the_seam_s_rules() {
        let spec = ProblemSpec::new(vec![0.0, 0.0], None, None, None).unwrap();
        let wrong = [
            (1.0, 0.0),
            (1.0, -0.1),
            (0.1, 1.0),
            (f64::INFINITY, 1.0),
            (f64::NAN, 1.0),
            (1.0, f64::NAN),
        ];
        for (first, smallest) in wrong {
            let mut search = PatternSearch::new(first, smallest);
            let refused = search.init(&spec).unwrap_err();
            assert!(
                matches!(refused, OptError::InvalidConfig { .. }),
                "{first} {smallest}"
            );
        }
        assert!(PatternSearch::new(1.0, 1.0).init(&spec).is_ok());

        let mut search = PatternSearch::new(1.0, 0.5);
        assert_eq!(search.ask(), Vec::<Vec<f64>>::new());
        assert_eq!(search.tell(&[]), Err(OptError::NotInitialized));
        assert_eq!(
            (search.name(), search.needs_gradient()),
            ("pattern-search", false)
        );

        search.init(&spec).unwrap();
        assert_eq!(search.ask(), [[0.0, 0.0]]);
        let scored = |x: f64, y: f64, loss| {
            CandidateEvaluation::feasible(vec![x, y], EvaluatedPoint::loss_only(loss))
        };
        let count = |expected, actual| Err(OptError::EvaluationCountMismatch { expected, actual });
        assert_eq!(search.tell(&[]), count(1, 0));
        assert_eq!(search.tell(&[scored(0.0, 0.0, 5.0)]), Ok(()));
        let around = [[-1.0, 0.0], [1.0, 0.0], [0.0, -1.0], [0.0, 1.0]];
        assert_eq!(search.ask(), around);
        assert_eq!(search.tell(&[scored(1.0, 0.0, 4.0)]), count(4, 1));
        // The best of the four is taken, and the next four are around it at the same step.
        let told = [
            scored(-1.0, 0.0, 9.0),
            scored(1.0, 0.0, 4.0),
            scored(0.0, -1.0, 2.0),
            CandidateEvaluation::infeasible(vec![0.0, 1.0], InfeasibleDesign::new("outside")),
        ];
        assert_eq!(search.tell(&told), Ok(()));
        assert_eq!(
            search.ask(),
            [[-1.0, -1.0], [1.0, -1.0], [0.0, -2.0], [0.0, 0.0]]
        );
        // None of these is better, so the step halves; and then it is at its smallest.
        let worse = [
            scored(-1.0, -1.0, 2.0),
            scored(1.0, -1.0, 3.0),
            scored(0.0, -2.0, 3.0),
            scored(0.0, 0.0, 5.0),
        ];
        assert_eq!(search.tell(&worse), Ok(()));
        assert_eq!(
            search.ask(),
            [[-0.5, -1.0], [0.5, -1.0], [0.0, -1.5], [0.0, -0.5]]
        );
        assert_eq!(search.tell(&worse), Ok(()));
        assert_eq!(search.ask(), Vec::<Vec<f64>>::new());

        // In a corner of its bounds it asks only for the steps that stay inside them.
        let corner = ProblemSpec::new(
            vec![0.0, 1.0],
            Some(vec![0.0, 0.0]),
            Some(vec![1.0, 1.0]),
            None,
        )
        .unwrap();
        search.init(&corner).unwrap();
        assert_eq!(search.ask(), [[0.0, 1.0]]);
        assert_eq!(search.tell(&[scored(0.0, 1.0, 5.0)]), Ok(()));
        assert_eq!(search.ask(), [[1.0, 1.0], [0.0, 0.0]]);
    }
}
