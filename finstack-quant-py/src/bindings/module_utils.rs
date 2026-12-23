//! Shared utilities for registering Python submodules.
//!
//! The compiled extension is installed as `finstack_quant.finstack_quant`, but
//! its submodules are part of the public `finstack_quant` tree: every compiled
//! module is named by its public import path (`finstack_quant.models.credit.lgd`),
//! never by its location inside the extension.
//!
//! [`new_submodule`] creates a module with that name. The name is derived from
//! the parent's `__package__` (the root sets it to [`ROOT_PACKAGE`]) and set at
//! creation, so `__name__`, `__package__` and the `__module__` of every function
//! added afterwards are all the public path from the start.
//!
//! [`attach_submodule`] gives each compiled module a package spec and
//! registers it in `sys.modules` under its public import path.
//!
//! [`register_submodule`] does both around the caller's own additions, with the
//! module's docstring and `__all__`.

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Canonical qualified name of the public Python package root.
pub(crate) const ROOT_PACKAGE: &str = "finstack_quant";

/// Create the compiled submodule `name` of `parent`, named by its public
/// import path.
///
/// The path is `parent.__package__` followed by `.name`; both `__name__` and
/// `__package__` of the new module are set to it, so its own submodules and
/// the functions added to it inherit the public path.
///
/// # Arguments
///
/// * `parent` - Compiled module the new module will be attached to; its
///   `__package__` must hold its public path (the root holds [`ROOT_PACKAGE`]).
/// * `name` - Attribute name of the new module under `parent`, without dots.
///
/// # Errors
///
/// Returns a `RuntimeError` when `parent.__package__` is not a string, and
/// propagates failures to create the module or set its attributes.
pub(crate) fn new_submodule<'py>(
    parent: &Bound<'py, PyModule>,
    name: &str,
) -> PyResult<Bound<'py, PyModule>> {
    let parent_path: String = parent.getattr("__package__")?.extract().map_err(|_| {
        crate::errors::runtime_error(format!(
            "cannot register compiled submodule {name:?}: parent module has no __package__"
        ))
    })?;
    let path = format!("{parent_path}.{name}");
    let module = PyModule::new(parent.py(), &path)?;
    module.setattr("__package__", &path)?;
    Ok(module)
}

/// Create, fill and attach the compiled submodule `name` of `parent`.
///
/// # Arguments
///
/// * `parent` - Compiled module that receives the new one; see [`new_submodule`].
/// * `name` - Attribute name of the new module under `parent`, without dots.
/// * `doc` - Module docstring, from `pydoc!(module, "__module__")`.
/// * `exports` - Public names in order, stored as `__all__`.
/// * `add_items` - Adds the module's classes, functions and nested submodules.
///
/// # Errors
///
/// Propagates failures to create the module, add its items or attach it.
pub(crate) fn register_submodule(
    parent: &Bound<'_, PyModule>,
    name: &str,
    doc: &str,
    exports: &[&str],
    add_items: impl FnOnce(&Bound<'_, PyModule>) -> PyResult<()>,
) -> PyResult<()> {
    let module = new_submodule(parent, name)?;
    module.setattr("__doc__", doc)?;
    add_items(&module)?;
    module.setattr("__all__", PyList::new(parent.py(), exports)?)?;
    attach_submodule(parent, &module)
}

/// Attach a compiled module to its parent and register its public import path.
///
/// The package spec uses an empty search path. The extension creates its
/// compiled descendants and registers them by their full names.
///
/// # Arguments
///
/// * `parent` - Module that receives `module` as an attribute named by the
///   last component of `module.__name__`.
/// * `module` - Compiled submodule created by [`new_submodule`].
///
/// # Errors
///
/// Propagates failures to set attributes, build the package spec, or update
/// `sys.modules`.
pub(crate) fn attach_submodule(
    parent: &Bound<'_, PyModule>,
    module: &Bound<'_, PyModule>,
) -> PyResult<()> {
    parent.add_submodule(module)?;
    let py = parent.py();
    let path = module.name()?;
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("is_package", true)?;
    let spec = PyModule::import(py, "importlib.machinery")?
        .getattr("ModuleSpec")?
        .call((&path, py.None()), Some(&kwargs))?;
    module.setattr("__path__", spec.getattr("submodule_search_locations")?)?;
    module.setattr("__spec__", spec)?;
    PyModule::import(py, "sys")?
        .getattr("modules")?
        .set_item(path, module)
}
