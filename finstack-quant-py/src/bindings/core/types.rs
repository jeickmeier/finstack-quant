//! Python bindings for `finstack_quant_core::types`.

use crate::bindings::macros::{label_enum, typed_or_label, wire_methods};
use crate::errors::{core_to_py, type_error};
use finstack_quant_core::types::{Attributes, Bps, CreditRating, Rate};
use pyo3::IntoPyObjectExt;
use pyo3::basic::CompareOp;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule, PyString, PyType};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[inline]
fn canonical_f64_bits(value: f64) -> u64 {
    (value + 0.0).to_bits()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate")]
#[pyclass(
    module = "finstack_quant.core.types",
    name = "Rate",
    frozen,
    eq,
    ord,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub struct PyRate {
    /// Underlying Rust rate.
    pub(crate) inner: Rate,
}

impl PyRate {
    /// Build a Python wrapper from a Rust [`Rate`].
    pub(crate) fn from_inner(inner: Rate) -> Self {
        Self { inner }
    }
}

/// Extract a numeric rate input as `f64`, rejecting `bool` (a Python `int`
/// subclass) so `True` never becomes a rate of one.
fn numeric_rate_input(value: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
    if crate::bindings::dataframe_utils::is_bool_scalar(value) {
        return Err(type_error(format!("{what} must be a number, not bool")));
    }
    value
        .extract::<f64>()
        .map_err(|_| type_error(format!("{what} must be a number")))
}

impl Hash for PyRate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        canonical_f64_bits(self.inner.as_decimal()).hash(state);
    }
}

#[pymethods]
impl PyRate {
    #[classattr]
    const ZERO: PyRate = PyRate { inner: Rate::ZERO };

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.__init__")]
    #[new]
    #[pyo3(text_signature = "(value)")]
    fn new(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        if let Ok(text) = value.cast::<PyString>() {
            return text
                .to_str()?
                .parse::<Rate>()
                .map(Self::from_inner)
                .map_err(core_to_py);
        }
        if crate::bindings::dataframe_utils::is_bool_scalar(value) {
            return Err(type_error(
                "Rate value must be a float or a str quote, not bool",
            ));
        }
        let decimal: f64 = value
            .extract()
            .map_err(|_| type_error("Rate value must be a float or a str quote"))?;
        Rate::from_decimal(decimal)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.from_percent")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, percent)")]
    fn from_percent(_cls: &Bound<'_, PyType>, percent: &Bound<'_, PyAny>) -> PyResult<Self> {
        Rate::from_percent(numeric_rate_input(percent, "percent")?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.from_bp")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, bp)")]
    fn from_bp(_cls: &Bound<'_, PyType>, bp: &Bound<'_, PyAny>) -> PyResult<Self> {
        Rate::from_bp(numeric_rate_input(bp, "bp")?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.abs")]
    #[pyo3(text_signature = "($self)")]
    fn abs(&self) -> Self {
        Self::from_inner(self.inner.abs())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.is_zero")]
    #[pyo3(text_signature = "($self)")]
    fn is_zero(&self) -> bool {
        self.inner.is_zero()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.is_positive")]
    #[pyo3(text_signature = "($self)")]
    fn is_positive(&self) -> bool {
        self.inner.is_positive()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.is_negative")]
    #[pyo3(text_signature = "($self)")]
    fn is_negative(&self) -> bool {
        self.inner.is_negative()
    }

    fn __repr__(&self) -> String {
        format!("Rate(decimal={:?})", self.inner.as_decimal())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __add__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = extract_rate_or_basis_points(other)?;
        self.inner
            .checked_add(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __sub__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = extract_rate_or_basis_points(other)?;
        self.inner
            .checked_sub(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __mul__(&self, rhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = numeric_rate_input(rhs, "scalar")?;
        self.inner
            .checked_mul(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __rmul__(&self, lhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        self.__mul__(lhs)
    }

    fn __truediv__(&self, rhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = numeric_rate_input(rhs, "divisor")?;
        self.inner
            .checked_div(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __neg__(&self) -> Self {
        Self::from_inner(-self.inner)
    }
}

crate::bindings::macros::py_getters!(PyRate |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.as_decimal")]
    as_decimal -> f64 = s.inner.as_decimal();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.as_percent")]
    as_percent -> PyResult<f64> = s.inner.as_percent().map_err(core_to_py);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Rate.as_bp")]
    as_bp -> PyResult<f64> = s.inner.as_bp().map_err(core_to_py);
});

wire_methods!(PyRate, Rate, "Rate", module = "finstack_quant.core.types");

/// Accept a `Rate` or a `Bps` operand and return it as a `Rate`.
fn extract_rate_or_basis_points(obj: &Bound<'_, PyAny>) -> PyResult<Rate> {
    if let Ok(rate) = obj.extract::<PyRef<'_, PyRate>>() {
        return Ok(rate.inner);
    }
    if let Ok(bps) = obj.extract::<PyRef<'_, PyBps>>() {
        return Ok(bps.inner.as_rate());
    }
    Err(type_error("expected Rate or Bps"))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps")]
#[pyclass(
    module = "finstack_quant.core.types",
    name = "Bps",
    frozen,
    eq,
    ord,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct PyBps {
    /// Underlying Rust basis-point value.
    pub(crate) inner: Bps,
}

impl PyBps {
    /// Build a Python wrapper from a Rust [`Bps`].
    pub(crate) fn from_inner(inner: Bps) -> Self {
        Self { inner }
    }
}

impl Hash for PyBps {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.inner.as_bp().hash(state);
    }
}

/// Extract an integer scalar for [`PyBps`] arithmetic, rejecting `bool`.
fn int_bps_scalar(value: &Bound<'_, PyAny>, what: &str) -> PyResult<i32> {
    if crate::bindings::dataframe_utils::is_bool_scalar(value) {
        return Err(type_error(format!("{what} must be an int, not bool")));
    }
    value.extract::<i32>()
}

#[pymethods]
impl PyBps {
    #[classattr]
    const ZERO: PyBps = PyBps { inner: Bps::ZERO };

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.__init__")]
    #[new]
    #[pyo3(text_signature = "(bp)")]
    fn new(bp: &Bound<'_, PyAny>) -> PyResult<Self> {
        let bp = numeric_rate_input(bp, "bp")?;
        Bps::try_new(bp).map(Self::from_inner).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.checked_abs")]
    #[pyo3(text_signature = "($self)")]
    fn checked_abs(&self) -> PyResult<Self> {
        self.inner
            .checked_abs()
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.is_zero")]
    #[pyo3(text_signature = "($self)")]
    fn is_zero(&self) -> bool {
        self.inner.is_zero()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.is_positive")]
    #[pyo3(text_signature = "($self)")]
    fn is_positive(&self) -> bool {
        self.inner.is_positive()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.is_negative")]
    #[pyo3(text_signature = "($self)")]
    fn is_negative(&self) -> bool {
        self.inner.is_negative()
    }

    fn __repr__(&self) -> String {
        format!("Bps({})", self.inner.as_bp())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __add__(&self, other: PyRef<Self>) -> PyResult<Self> {
        self.inner
            .checked_add(other.inner)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __sub__(&self, other: PyRef<Self>) -> PyResult<Self> {
        self.inner
            .checked_sub(other.inner)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __mul__(&self, rhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = int_bps_scalar(rhs, "scalar")?;
        self.inner
            .checked_mul(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __rmul__(&self, lhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        self.__mul__(lhs)
    }

    fn __truediv__(&self, rhs: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = int_bps_scalar(rhs, "divisor")?;
        self.inner
            .checked_div(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __neg__(&self) -> PyResult<Self> {
        self.inner
            .checked_neg()
            .map(Self::from_inner)
            .map_err(core_to_py)
    }
}

crate::bindings::macros::py_getters!(PyBps |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.as_decimal")]
    as_decimal -> f64 = s.inner.as_decimal();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.as_bp")]
    as_bp -> i32 = s.inner.as_bp();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.as_percent")]
    as_percent -> f64 = s.inner.as_percent();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Bps.as_rate")]
    as_rate -> PyRate = PyRate::from_inner(s.inner.as_rate());
});

wire_methods!(PyBps, Bps, "Bps", module = "finstack_quant.core.types");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating")]
#[pyclass(
    module = "finstack_quant.core.types",
    name = "CreditRating",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct PyCreditRating {
    /// Underlying Rust credit rating.
    pub(crate) inner: CreditRating,
}

impl PyCreditRating {
    /// Build a Python wrapper from a Rust [`CreditRating`].
    pub(crate) fn from_inner(inner: CreditRating) -> Self {
        Self { inner }
    }
}

label_enum!(PyCreditRating, CreditRating, "CreditRating", module = "finstack_quant.core.types", {
    AAA => AAA,
    AA_PLUS => AAPlus,
    AA => AA,
    AA_MINUS => AAMinus,
    A_PLUS => APlus,
    A => A,
    A_MINUS => AMinus,
    BBB_PLUS => BBBPlus,
    BBB => BBB,
    BBB_MINUS => BBBMinus,
    BB_PLUS => BBPlus,
    BB => BB,
    BB_MINUS => BBMinus,
    B_PLUS => BPlus,
    B => B,
    B_MINUS => BMinus,
    CCC_PLUS => CCCPlus,
    CCC => CCC,
    CCC_MINUS => CCCMinus,
    CC => CC,
    C => C,
    D => D,
    NR => NR,
});

#[pymethods]
impl PyCreditRating {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.from_name")]
    #[classmethod]
    fn from_name(_cls: &Bound<'_, PyType>, name: &str) -> PyResult<Self> {
        CreditRating::from_name(name)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.is_investment_grade")]
    #[pyo3(text_signature = "($self)")]
    fn is_investment_grade(&self) -> bool {
        self.inner.is_investment_grade()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.is_speculative_grade")]
    #[pyo3(text_signature = "($self)")]
    fn is_speculative_grade(&self) -> bool {
        self.inner.is_speculative_grade()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.is_default")]
    #[pyo3(text_signature = "($self)")]
    fn is_default(&self) -> bool {
        self.inner.is_default()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.to_moodys_string")]
    #[pyo3(text_signature = "($self)")]
    fn to_moodys_string(&self) -> PyResult<&'static str> {
        self.inner.to_moodys_string().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "CreditRating.notches_to")]
    #[pyo3(text_signature = "($self, other)")]
    fn notches_to(&self, other: &Bound<'_, PyAny>) -> PyResult<i32> {
        let rhs = extract_credit_rating(other)?;
        self.inner.notches_to(rhs).map_err(core_to_py)
    }

    fn __hash__(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.inner.hash(&mut hasher);
        hasher.finish()
    }

    fn __richcmp__(
        &self,
        other: &Bound<'_, PyAny>,
        op: CompareOp,
        py: Python<'_>,
    ) -> PyResult<Py<PyAny>> {
        if let Ok(rhs) = other.extract::<PyRef<'_, PyCreditRating>>() {
            return match op {
                CompareOp::Eq => (self.inner == rhs.inner).into_py_any(py),
                CompareOp::Ne => (self.inner != rhs.inner).into_py_any(py),
                _ => match self.inner.partial_cmp(&rhs.inner) {
                    Some(ordering) => op.matches(ordering).into_py_any(py),
                    None => Err(type_error(format!(
                        "CreditRating {} is not ordered against {}: NR is unrated status",
                        self.inner, rhs.inner
                    ))),
                },
            };
        }
        Ok(py.NotImplemented())
    }
}

wire_methods!(
    PyCreditRating,
    CreditRating,
    "CreditRating",
    module = "finstack_quant.core.types",
    json_only
);

typed_or_label!(
    pub(crate) fn extract_credit_rating -> CreditRating,
    PyCreditRating,
    "CreditRating or rating str",
    |label| label.parse().map_err(core_to_py)
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes")]
#[pyclass(
    module = "finstack_quant.core.types",
    name = "Attributes",
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyAttributes {
    /// Underlying Rust attribute bag.
    pub(crate) inner: Attributes,
}

impl PyAttributes {
    /// Build a Python wrapper from Rust [`Attributes`].
    pub(crate) fn from_inner(inner: Attributes) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyAttributes {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.__init__")]
    #[new]
    fn new() -> Self {
        Self::from_inner(Attributes::new())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.add_tag")]
    #[pyo3(text_signature = "($self, tag)")]
    fn add_tag(&mut self, tag: &str) {
        self.inner.add_tag(tag);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.has_tag")]
    #[pyo3(text_signature = "($self, tag)")]
    fn has_tag(&self, tag: &str) -> bool {
        self.inner.has_tag(tag)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.matches_selector")]
    #[pyo3(text_signature = "($self, selector)")]
    fn matches_selector(&self, selector: &str) -> bool {
        self.inner.matches_selector(selector)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.get_meta")]
    #[pyo3(text_signature = "($self, key)")]
    fn get_meta(&self, key: &str) -> Option<String> {
        self.inner.get_meta(key).map(str::to_string)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.set_meta")]
    #[pyo3(text_signature = "($self, key, value)")]
    fn set_meta(&mut self, key: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let value: String = value.str()?.extract()?;
        self.inner.set_meta(key, value);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.contains_meta_key")]
    #[pyo3(text_signature = "($self, key)")]
    fn contains_meta_key(&self, key: &str) -> bool {
        self.inner.contains_meta_key(key)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.keys")]
    #[pyo3(text_signature = "($self)")]
    fn keys(&self) -> Vec<String> {
        self.inner.meta.keys().cloned().collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.items")]
    #[pyo3(text_signature = "($self)")]
    fn items(&self) -> Vec<(String, String)> {
        self.inner
            .meta
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    fn __getitem__(&self, key: &str) -> PyResult<String> {
        self.inner
            .get_meta(key)
            .map(str::to_string)
            .ok_or_else(|| crate::errors::key_error(key.to_string()))
    }

    fn __contains__(&self, key: &str) -> bool {
        self.inner.contains_meta_key(key)
    }

    fn __repr__(&self) -> String {
        format!(
            "Attributes(tags={:?}, meta={:?})",
            self.tags(),
            self.items()
        )
    }

    fn __len__(&self) -> usize {
        self.inner.meta.len()
    }
}

crate::bindings::macros::py_getters!(PyAttributes |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "Attributes.tags")]
    tags -> Vec<String> = s.inner.tags.iter().cloned().collect();
});

wire_methods!(
    PyAttributes,
    Attributes,
    "Attributes",
    module = "finstack_quant.core.types"
);

/// Register the `finstack_quant.core.types` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "types")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.types", "__module__"),
    )?;

    m.add_class::<PyRate>()?;
    m.add_class::<PyBps>()?;
    m.add_class::<PyCreditRating>()?;
    m.add_class::<PyAttributes>()?;
    let all = PyList::new(py, ["Attributes", "Bps", "CreditRating", "Rate"])?;
    m.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
