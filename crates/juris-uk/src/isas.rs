//! ISA and Lifetime ISA subscriptions as a pure function of the limits left (uk.md §13).
//! [`crate::rules`] calls it from `contribute` and turns the answer into a contribution result,
//! effects and warnings.

/// What a Lifetime ISA adds to the ISA rules for one subscription (uk.md §13.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifetime {
    /// The Lifetime ISA limit left this tax year (£4,000 a year [S92]).
    pub room: f64,
    /// The share of the subscription's months before the holder's 50th birthday: none is allowed
    /// after it [S92].
    pub before_50: f64,
    /// The government bonus as a share of a qualifying subscription (25% [S94 Sch. para 1(1)]).
    pub bonus_rate: f64,
}

/// How one subscription is taken (uk.md §13.1-§13.3).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Subscription {
    /// What is subscribed: it counts against the limits.
    pub accepted: f64,
    /// What a Lifetime ISA can't take after the 50th birthday.
    pub after_50: f64,
    /// What is above the limits left, after `after_50`.
    pub over_limit: f64,
    /// The Lifetime ISA bonus on what is subscribed, credited with it.
    pub bonus: f64,
}

impl Subscription {
    /// Everything refused.
    pub fn refused(&self) -> f64 {
        self.after_50 + self.over_limit
    }
}

/// A subscription of `asked` with `isa_room` left of the overall £20,000 (uk.md §13.1, §13.2:
/// all of a person's ISAs together, Lifetime ISA subscriptions before the bonus included), and,
/// for a Lifetime ISA, its own limit and age test (§13.3). uk.md §13.2 "Model at 1.0": any excess
/// is reduced with a warning, so it is refused here.
pub fn subscribe(asked: f64, isa_room: f64, lifetime: Option<Lifetime>) -> Subscription {
    let asked = asked.max(0.0);
    let mut room = isa_room.max(0.0);
    let mut eligible = asked;
    let mut bonus_rate = 0.0;
    if let Some(l) = lifetime {
        eligible = asked * l.before_50.clamp(0.0, 1.0);
        room = room.min(l.room.max(0.0));
        bonus_rate = l.bonus_rate.max(0.0);
    }
    let accepted = eligible.min(room);
    Subscription { accepted, after_50: asked - eligible, over_limit: eligible - accepted, bonus: accepted * bonus_rate }
}
