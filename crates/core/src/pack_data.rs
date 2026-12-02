//! What a pack carries that the core does not read: its facts and decisions ([`PackData`]), its
//! state through a run ([`PackState`]) and the changes its hooks make to that state
//! ([`PackEffects`]) (docs/07 §5.6, §6.1 "Pack state"). Seam-owned.

use std::any::Any;
use std::fmt::Debug;

use serde::{Deserialize, Serialize};

/// Pack-specific facts or decisions, stored as a serde value and parsed by the pack into its own
/// typed struct (§5.6). It appears on the person, the account, the entitlement and the scenario.
/// A pack rejects unknown fields and reports each problem with a path.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(transparent)]
pub struct PackData(pub serde_json::Value);

impl Default for PackData {
    /// An empty map: no pack data.
    fn default() -> Self {
        Self(serde_json::Value::Object(serde_json::Map::new()))
    }
}

/// The object-safe face of a value a pack keeps in [`PackState`] or [`PackEffects`].
trait Opaque: Any + Send + Sync + Debug {
    fn clone_box(&self) -> Box<dyn Opaque>;
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Any + Clone + Send + Sync + Debug> Opaque for T {
    fn clone_box(&self) -> Box<dyn Opaque> {
        Box::new(self.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The pack's state through a run: allowances used, flags, clocks (§6.1 "Pack state"). Plain data:
/// `Clone + Send + Sync`, so a prepared run that holds one can be shared across paths. Opaque to
/// the core, which keeps one copy per path and lends it read-only to every hook. Only
/// `Rules::apply` changes it.
#[derive(Debug)]
pub struct PackState(Box<dyn Opaque>);

impl PackState {
    /// Wraps the pack's own state type.
    pub fn new<T: Any + Clone + Send + Sync + Debug>(state: T) -> Self {
        Self(Box::new(state))
    }

    /// The pack's state, if it is of type `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.as_any().downcast_ref()
    }

    /// The pack's state for `Rules::apply` to change, if it is of type `T`.
    pub fn get_mut<T: Any>(&mut self) -> Option<&mut T> {
        self.0.as_any_mut().downcast_mut()
    }
}

impl Clone for PackState {
    fn clone(&self) -> Self {
        Self(self.0.clone_box())
    }
}

/// Changes a hook makes to pack state, returned inside its result (§6.1 "Pack state"). The core
/// passes them to `Rules::apply` as soon as the hook returns, except in a solver trial that is
/// thrown away (§6.1 "State within a period").
#[derive(Debug, Default)]
pub struct PackEffects(Option<Box<dyn Opaque>>);

impl PackEffects {
    /// No change.
    pub fn none() -> Self {
        Self(None)
    }

    /// Wraps the pack's own effects type.
    pub fn new<T: Any + Clone + Send + Sync + Debug>(effects: T) -> Self {
        Self(Some(Box::new(effects)))
    }

    /// True when the hook changes nothing.
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }

    /// The pack's effects, if there are any and they are of type `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.as_deref().and_then(|e| e.as_any().downcast_ref())
    }
}

impl Clone for PackEffects {
    fn clone(&self) -> Self {
        Self(self.0.as_deref().map(|e| e.clone_box()))
    }
}
