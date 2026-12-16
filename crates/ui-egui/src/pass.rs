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

/// Whether what is taken now is acted on: a real run of a pass that is kept. A pass egui will discard, such as one
/// whose task tiles found new row heights, draws again at once, and its controls may sit at other ids there; a focus
/// asked for in it would go to an id the kept pass never draws (#480).
fn kept(ctx: &Context) -> bool {
    real(ctx) && !ctx.will_discard()
}

/// Takes what `slot` holds in a real run of a kept pass. A measuring run, or a pass egui will discard, leaves it for
/// the next real run to take, and gets `None`.
pub fn take<T>(ctx: &Context, slot: &mut Option<T>) -> Option<T> {
    if kept(ctx) { slot.take() } else { None }
}

/// Takes `flag` in a real run of a kept pass, leaving it `false`. A measuring run, or a pass egui will discard, leaves
/// it as it is and gets `false`.
pub fn take_flag(ctx: &Context, flag: &mut bool) -> bool {
    kept(ctx) && std::mem::take(flag)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A pass egui will discard leaves what it would take for the pass that follows, which is kept and takes it (#480).
    #[test]
    fn a_pass_egui_discards_leaves_the_slot_for_the_pass_it_keeps() {
        let ctx = Context::default();
        ctx.options_mut(|o| o.max_passes = 2.try_into().expect("two passes"));
        let mut slot = Some(1);
        let mut flag = true;
        let mut taken = Vec::new();
        let output = ctx.run_ui(Default::default(), |ui| {
            let ctx = ui.ctx().clone();
            if ctx.current_pass_index() == 0 {
                ctx.request_discard("the test asks for another pass");
            }
            taken.push((take(&ctx, &mut slot), take_flag(&ctx, &mut flag), slot.is_some(), flag));
        });
        output.drop_without_applying_deltas();
        assert_eq!(taken.len(), 2, "the window ran two passes: {taken:?}");
        assert_eq!(taken.first(), Some(&(None, false, true, true)), "the discarded pass takes nothing and leaves it");
        assert_eq!(taken.get(1), Some(&(Some(1), true, false, false)), "the kept pass takes it");
    }
}
