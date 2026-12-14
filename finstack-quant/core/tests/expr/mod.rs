//! Expression engine test suite.
//!
//! Organized by concern:
//! - `ast`: AST construction and structural equality
//! - `context`: `SimpleContext` column resolution
//! - `eval`: Core evaluation infrastructure
//! - `functions`: Function-specific behavior tests
//! - `serde`: Serialization/deserialization tests

mod ast;

mod context;

mod eval;

mod functions;

#[path = "serde.rs"]
mod expr_serde;
