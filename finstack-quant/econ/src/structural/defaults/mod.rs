//! Global dynamic programming, sovereign credit and spectral collocation.
//!
//! [`crate::sovereign_default()`] jointly determines debt prices and borrowing
//! choices. [`crate::collocation()`] instead accepts polynomial rewards and state
//! transitions for a bounded scalar decision.

mod borrower;
mod collocation;
mod events;
mod grid;
mod polynomial;
mod sovereign;

pub use borrower::DefaultMethod;
pub use collocation::{
    CollocationFit, CollocationImpulse, CollocationResponse, CollocationSpec, ProjectionTerm,
    Refinement, collocation,
};
pub use events::{DefaultEvent, DefaultSimulation, DefaultStudy};
pub use grid::ProjectionGrid;
pub use sovereign::{DefaultFit, DefaultSpec, sovereign_default};
