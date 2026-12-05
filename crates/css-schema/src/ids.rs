//! Identifiers.

use serde::{Deserialize, Serialize};

/// A component: a catalog number and the component's number within it.
///
/// Catalog 0 is `core`. Numbers are explicit, stable and never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ComponentId {
    /// The catalog number; 0 is `core`.
    pub catalog: u16,
    /// The component number within the catalog.
    pub index: u16,
}
