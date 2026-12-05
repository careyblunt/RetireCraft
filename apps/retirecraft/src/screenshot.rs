//! Screenshot mode (docs/07 §11.6): the real window, drawn by the same code and the same renderer as in use, saved as a
//! PNG once it has settled, with the accessibility tree of that frame written beside it (`out.png` gets `out.a11y.txt`).
//! A run's script ([`crate::script`]) goes first: the picture waits for it, and a script that fails ends the run with its
//! reason and no picture.

use crate::i18n::trf;
use craft::egui::accesskit::{Node, NodeId, Role};
use craft::egui::{ColorImage, Context, ScreenshotCallback, ViewportCommand, ViewportId};
use craft::png::{Layout, write_8bit};
use craft::ui::runtime::egui::access::AccessTree;
use craft::ui::runtime::windows::WindowHost;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the window draws before the picture is taken, so that fades and the first layout have finished.
const SETTLE: Duration = Duration::from_millis(1500);
/// The least number of frames before the picture is taken.
const SETTLE_FRAMES: u32 = 10;

/// How long the window may take to give a picture, from when the run's script is done, before the run is given up with an
/// error (a window that never draws, or a platform that never answers the request, would otherwise hang a script for
/// ever). The script's own steps are not counted: each ends in its own time, and a slow build takes longer over them.
const LIMIT: Duration = Duration::from_secs(30);

/// What came of the capture: `None` until it ends.
pub type Outcome = Arc<Mutex<Option<Result<(), String>>>>;

/// Takes one picture of the window and closes it.
pub struct Capture {
    path: PathBuf,
    started: Option<Instant>,
    frames: u32,
    /// The frame the picture was asked for in, once it was.
    requested: Option<u64>,
    /// The tree of the frame the picture was asked for in, kept from the next frame on.
    tree: Option<Arc<AccessTree>>,
    /// When the script was found done, from which the window settles before the picture.
    ready: Option<Instant>,
    image: Arc<Mutex<Option<Arc<ColorImage>>>>,
    outcome: Outcome,
    limit: Duration,
}

impl Capture {
    /// A capture that saves the picture at `path`, and the place where its outcome is left.
    pub fn new(path: PathBuf) -> (Self, Outcome) {
        let outcome = Outcome::default();
        (
            Capture {
                path,
                started: None,
                frames: 0,
                requested: None,
                tree: None,
                ready: None,
                image: Arc::default(),
                outcome: outcome.clone(),
                limit: LIMIT,
            },
            outcome,
        )
    }

    /// The same capture with another time limit, measured from when the script is done.
    #[must_use]
    pub fn limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// Called every frame, before it is drawn, with how the run's script ended: `None` while it runs.
    pub fn step(&mut self, ctx: &Context, script: Option<Result<(), String>>) {
        ctx.request_repaint();
        self.started.get_or_insert_with(|| {
            // The tree is kept from the first pass after this, which the settling time covers.
            WindowHost::of(ctx).keep_access_trees();
            Instant::now()
        });
        self.frames += 1;
        if let Some(Err(message)) = script {
            let mut outcome = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
            if outcome.is_none() {
                *outcome = Some(Err(message));
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let ready = match (script, self.ready) {
            (_, Some(ready)) => ready,
            (Some(_), None) => {
                self.frames = 0;
                *self.ready.insert(Instant::now())
            }
            // The script is still running.
            (None, None) => return,
        };
        // The frame the picture was asked in has been drawn when this frame starts, and its tree is the one kept: it is
        // taken now, so the tree written is of the frame in the picture, not of a later one (#309).
        let frame = ctx.cumulative_frame_nr();
        if self.requested.is_some_and(|asked| frame > asked) && self.tree.is_none() {
            self.tree = WindowHost::of(ctx).access_tree(ViewportId::ROOT);
        }
        let taken = self.image.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(image) = taken {
            let result = save(&self.path, &image, self.tree.as_deref());
            *self.outcome.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if ready.elapsed() >= self.limit {
            let seconds = self.limit.as_secs().to_string();
            let mut outcome = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
            if outcome.is_none() {
                *outcome = Some(Err(trf("No picture was taken within {seconds} seconds.", &[("seconds", &seconds)])));
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else if self.requested.is_none() && self.frames >= SETTLE_FRAMES && ready.elapsed() >= SETTLE {
            self.requested = Some(frame);
            let (slot, wake) = (self.image.clone(), ctx.clone());
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(ScreenshotCallback::new(move |image| {
                *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(image);
                wake.request_repaint();
            })));
        }
    }
}

/// Writes the picture and, beside it, the tree.
fn save(path: &Path, image: &ColorImage, tree: Option<&AccessTree>) -> Result<(), String> {
    let shown = path.display().to_string();
    let [width, height] = image.size;
    let file = std::fs::File::create(path).map_err(|e| {
        trf("The picture could not be created at {path}: {error}", &[("path", &shown), ("error", &e.to_string())])
    })?;
    let (width, height) = (u32::try_from(width).unwrap_or(0), u32::try_from(height).unwrap_or(0));
    write_8bit(std::io::BufWriter::new(file), width, height, Layout::Rgba, image.as_raw()).map_err(|e| {
        trf("The picture could not be saved to {path}: {error}", &[("path", &shown), ("error", &e.to_string())])
    })?;
    let tree = tree.ok_or_else(|| trf("The window gave no accessibility tree.", &[]))?;
    let tree_path = path.with_extension("a11y.txt");
    std::fs::write(&tree_path, describe(tree)).map_err(|e| {
        trf(
            "The accessibility tree could not be saved to {path}: {error}",
            &[("path", &tree_path.display().to_string()), ("error", &e.to_string())],
        )
    })
}

/// The accessibility tree as indented lines, one for each node a screen reader reaches: the role, the name, a heading's
/// level, the value and the state.
/// Nodes that only group others and have no name are left out, and their children take their place.
pub fn describe(tree: &AccessTree) -> String {
    let update = tree.update();
    let nodes: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, node)| (*id, node)).collect();
    let mut out = String::new();
    if let Some(info) = &update.tree {
        walk(&nodes, info.root, update.focus, 0, &mut out);
    }
    out
}

fn walk(nodes: &HashMap<NodeId, &Node>, id: NodeId, focus: NodeId, depth: usize, out: &mut String) {
    let Some(node) = nodes.get(&id) else { return };
    if node.is_hidden() {
        return;
    }
    let named = node.label().is_some_and(|label| !label.trim().is_empty());
    let shown = named || !matches!(node.role(), Role::GenericContainer | Role::Unknown);
    if shown {
        let _ = write!(out, "{}{:?}", "  ".repeat(depth), node.role());
        if let Some(label) = node.label() {
            let _ = write!(out, " {label:?}");
        }
        // AccessKit's level is zero-based; the line shows the level a screen reader announces.
        if let Some(level) = node.level() {
            out.push_str(" level");
            let _ = write!(out, " {}", level.saturating_add(1));
        }
        // A label's words are its value too; any other node's value (a slider's, a field's) is written.
        if let Some(value) = node.value().filter(|value| Some(*value) != node.label()) {
            out.push_str(" value");
            let _ = write!(out, " {value:?}");
        }
        if let Some(toggled) = node.toggled() {
            let _ = write!(out, " {toggled:?}");
        }
        if node.is_selected() == Some(true) {
            let _ = write!(out, " selected");
        }
        if node.is_disabled() {
            let _ = write!(out, " disabled");
        }
        if id == focus {
            let _ = write!(out, " focused");
        }
        out.push('\n');
    }
    for child in node.children() {
        walk(nodes, *child, focus, depth + usize::from(shown), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_gives_no_picture_in_time_ends_the_run_with_an_error() {
        let (mut capture, outcome) = {
            let (capture, outcome) = Capture::new(PathBuf::from("never-written.png"));
            (capture.limit(Duration::ZERO), outcome)
        };
        capture.step(&Context::default(), Some(Ok(())));
        let ended = outcome.lock().unwrap_or_else(PoisonError::into_inner).take();
        assert!(matches!(ended, Some(Err(message)) if message.contains('0')), "an error is left, not a silent success");
        assert!(!Path::new("never-written.png").exists());
    }

    #[test]
    fn a_script_that_failed_ends_the_run_with_its_reason_and_no_picture() {
        let (mut capture, outcome) = Capture::new(PathBuf::from("script-failed.png"));
        capture.step(&Context::default(), Some(Err("the form x did not open".to_owned())));
        let ended = outcome.lock().unwrap_or_else(PoisonError::into_inner).take();
        assert!(
            matches!(ended, Some(Err(message)) if message.contains("the form x")),
            "the script's reason is the run's"
        );
        assert!(!Path::new("script-failed.png").exists());
    }
}
