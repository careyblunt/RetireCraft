//! What a screen takes once a pass and hands to the window: the announcements it makes, the focus it moves, and a run
//! that has finished. A screen's `show` can run inside a measuring run, where craft-ui measures a container's contents
//! before the real run of the same pass. There craft-ui skips announcements and focus requests, so whatever was taken
//! and handed to them would be lost. craft-ui's container contract also asks that a body change no state in a measuring
//! run. So each of these takes only in a real run, and a measuring run leaves what it would take for the real run.

use craft::egui::Context;
use craft::ui::runtime::access::{self, Politeness};
use craft::ui::runtime::measure;

/// Whether this is a real run, one whose announcements and focus requests are made, and not a measuring run.
pub fn real(ctx: &Context) -> bool {
    !measure::active(ctx)
}

/// Takes what `slot` holds in a real run. A measuring run leaves it, for the real run to take, and gets `None`.
pub fn take<T>(ctx: &Context, slot: &mut Option<T>) -> Option<T> {
    if real(ctx) { slot.take() } else { None }
}

/// Takes `flag` in a real run, leaving it `false`. A measuring run leaves it as it is and gets `false`.
pub fn take_flag(ctx: &Context, flag: &mut bool) -> bool {
    real(ctx) && std::mem::take(flag)
}

/// Makes each announcement `said` takes, politely, in a real run. A measuring run does not call `said`, so what it
/// would take waits for the real run.
pub fn announce<I>(ctx: &Context, said: impl FnOnce() -> I)
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    if !real(ctx) {
        return;
    }
    for text in said() {
        access::announce(ctx, text.as_ref(), Politeness::Polite);
    }
}
