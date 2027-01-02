//! Stylized event-inspired stress template metadata and registry APIs.
//!
//! Discover embedded templates with [`crate::list_builtin_template_metadata`], then
//! get a validated scenario with [`crate::build_from_template`] or
//! [`crate::build_template_component`]. For scenario execution, use
//! [`crate::ScenarioEngine`].

pub(crate) mod json;
pub(crate) mod metadata;
pub(crate) mod registry;

pub(crate) use metadata::TemplateMetadata;
