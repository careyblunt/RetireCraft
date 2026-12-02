//! The timing harness the performance benches share (docs/07 §14.7, #35). The ops and UI benches both include it by
//! path, so the two print one format. Nothing here asserts a timing (rule 28): a bench only reports.
//!
//! Each measurement is warmed up, then timed for a fixed number of repetitions, and printed as one tab-separated line
//! that `cargo xtask bench` reads: `RESULT`, name, target in milliseconds (`-` when none), repetitions, then the
//! minimum, median and maximum in milliseconds.

use std::hint::black_box;
use std::time::Instant;

/// Whether the bench was asked for one tiny repetition of each measurement (`--quick`), to show that it runs.
pub fn quick() -> bool {
    std::env::args().any(|arg| arg == "--quick")
}

/// What one measurement is called, what the design spec asks of it, and how many times it runs.
pub struct Measure {
    /// The name `cargo xtask bench` shows and writes.
    pub name: &'static str,
    /// The §14.7 target in milliseconds, if this line is one of the four.
    pub target_ms: Option<f64>,
    /// Runs thrown away first, so caches and thread pools are warm.
    pub warmup: u32,
    /// Runs timed.
    pub reps: u32,
}

impl Measure {
    /// Runs `work` for the warm-up and the repetitions and prints the result line. `work` is given the run's number.
    /// A run that fails stops the bench: a time for a failed run would mean nothing.
    ///
    /// # Errors
    /// The first error `work` returns.
    pub fn run<T, E>(&self, work: impl FnMut(u32) -> Result<T, E>) -> Result<(), E> {
        self.run_after(|_| (), work)
    }

    /// As [`Measure::run`], with `setup` called before each run, outside its time: to let work the last run left going
    /// finish, so it does not compete with the next one.
    ///
    /// # Errors
    /// The first error `work` returns.
    pub fn run_after<T, E>(
        &self,
        mut setup: impl FnMut(u32),
        mut work: impl FnMut(u32) -> Result<T, E>,
    ) -> Result<(), E> {
        let (warmup, reps) = if quick() { (0, 1) } else { (self.warmup, self.reps) };
        for i in 0..warmup {
            setup(i);
            black_box(work(i)?);
        }
        let mut millis = Vec::new();
        for i in 0..reps {
            setup(warmup + i);
            let start = Instant::now();
            let done = work(warmup + i);
            let elapsed = start.elapsed();
            black_box(done?);
            millis.push(elapsed.as_secs_f64() * 1000.0);
        }
        millis.sort_by(f64::total_cmp);
        let at = |i: usize| millis.get(i).copied().unwrap_or(f64::NAN);
        let last = millis.len().saturating_sub(1);
        let median = (at(last / 2) + at(last.div_ceil(2))) / 2.0;
        let target = self.target_ms.map_or_else(|| "-".to_owned(), |t| t.to_string());
        println!("RESULT\t{}\t{target}\t{reps}\t{:.4}\t{median:.4}\t{:.4}", self.name, at(0), at(last));
        Ok(())
    }
}
