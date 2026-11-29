//! Python bindings for [`finstack_quant_core::money::Money`].

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::{FormatOpts, Money};
use pyo3::IntoPyObjectExt;
use pyo3::basic::CompareOp;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyFloat, PyInt, PyList, PyString, PyType};

use crate::bindings::core::config::{PyFinstackConfig, extract_rounding_mode};
use crate::bindings::core::currency::{PyCurrency, extract_currency};
use crate::bindings::macros::wire_methods;
use crate::errors::{core_to_py, type_error};

static DECIMAL_TYPE: PyOnceLock<Py<PyType>> = PyOnceLock::new();

fn decimal_type<'py>(py: Python<'py>) -> PyResult<&'py Bound<'py, PyType>> {
    DECIMAL_TYPE.import(py, "decimal", "Decimal")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money")]
#[pyclass(
    name = "Money",
    module = "finstack_quant.core.money",
    frozen,
    from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyMoney {
    /// Inner currency-tagged amount.
    pub(crate) inner: Money,
}

impl PyMoney {
    /// Build a [`PyMoney`] from an existing [`Money`].
    pub(crate) const fn from_inner(inner: Money) -> Self {
        Self { inner }
    }
}

/// Parse `obj` as a [`PyMoney`] and return the wrapped [`Money`].
fn extract_money(obj: &Bound<'_, PyAny>) -> PyResult<Money> {
    obj.extract::<PyRef<'_, PyMoney>>()
        .map(|m| m.inner)
        .map_err(|_| type_error("expected Money"))
}

/// Convert a Python ``decimal.Decimal`` into a `rust_decimal::Decimal` without
/// going through `f64`.
pub(crate) fn decimal_from_py(obj: &Bound<'_, PyAny>) -> PyResult<rust_decimal::Decimal> {
    if !is_python_decimal(obj)? {
        return Err(type_error("expected decimal.Decimal"));
    }
    parse_decimal_text(&obj.str()?)
}

fn parse_decimal_text(text: &Bound<'_, PyString>) -> PyResult<rust_decimal::Decimal> {
    finstack_quant_core::decimal::parse_decimal(text.to_str()?).map_err(core_to_py)
}

/// Read an exact integer, decimal string, or Python Decimal where available.
///
/// Returns `None` for other Python types so each caller can apply its own
/// float policy. Malformed or unrepresentable exact amounts raise
/// `ValueError` without trying binary floating-point conversion.
pub(crate) fn try_extract_exact_decimal(
    obj: &Bound<'_, PyAny>,
) -> PyResult<Option<rust_decimal::Decimal>> {
    if crate::bindings::dataframe_utils::is_bool_scalar(obj) || obj.is_instance_of::<PyFloat>() {
        return Ok(None);
    }
    if let Ok(text) = obj.cast::<PyString>() {
        return parse_decimal_text(text).map(Some);
    }
    if obj.is_instance_of::<PyInt>() || is_python_decimal(obj)? {
        return parse_decimal_text(&obj.str()?).map(Some);
    }
    Ok(None)
}

/// Convert a Rust decimal into Python ``decimal.Decimal`` without using `f64`.
pub(crate) fn decimal_to_py<'py>(
    py: Python<'py>,
    value: rust_decimal::Decimal,
) -> PyResult<Bound<'py, PyAny>> {
    Ok(decimal_type(py)?.call1((value.to_string(),))?.into_any())
}

/// Return true if `obj` is an instance of `decimal.Decimal` (or any subclass).
///
/// Uses the Python `isinstance` check rather than a string compare on
/// `type(obj).__name__`, so `MyDecimal(Decimal)` subclasses and any third-party
/// `Decimal`-named classes are distinguished correctly. The import resolves
/// through a cached `decimal.Decimal` type after the first call.
pub(crate) fn is_python_decimal(obj: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py = obj.py();
    obj.is_instance(decimal_type(py)?)
}

/// Build a [`Money`] from a Python amount that may be `float`, `int`,
/// `decimal.Decimal` or a decimal string. `int`, `Decimal` and `str` inputs
/// never pass through `f64`: the shared exact parser rejects values beyond
/// Decimal's 96-bit coefficient or 28-digit scale. A `float` is admitted
/// through its shortest round-trip decimal text.
pub(crate) fn money_from_amount(obj: &Bound<'_, PyAny>, ccy: Currency) -> PyResult<Money> {
    if crate::bindings::dataframe_utils::is_bool_scalar(obj) {
        return Err(type_error(
            "Money amount must be float, int, str, or decimal.Decimal",
        ));
    }
    if let Some(amount) = try_extract_exact_decimal(obj)? {
        return Ok(Money::from_decimal(amount, ccy));
    }
    let amount: f64 = obj
        .extract()
        .map_err(|_| type_error("Money amount must be float, int, str, or decimal.Decimal"))?;
    Money::new(amount, ccy).map_err(core_to_py)
}

impl PyMoney {
    /// Multiply by an exact scalar through `checked_mul`, or by a float
    /// through the named `checked_mul_f64` adapter.
    fn scale_by(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        match extract_scalar(other)? {
            Scalar::Exact(factor) => self.inner.checked_mul(factor),
            Scalar::Float(factor) => self.inner.checked_mul_f64(factor),
        }
        .map(Self::from_inner)
        .map_err(core_to_py)
    }
}

/// A Money scalar operand: exact (`int`, `decimal.Decimal`) or binary64 (`float`).
enum Scalar {
    /// Exact Decimal value of an `int` or `decimal.Decimal`.
    Exact(rust_decimal::Decimal),
    /// A `float`, admitted later through the named `f64` adapters.
    Float(f64),
}

/// Read a scalar operand; `bool` and other types raise `TypeError`.
fn extract_scalar(obj: &Bound<'_, PyAny>) -> PyResult<Scalar> {
    const EXPECTED: &str = "Money scalar must be float, int, or decimal.Decimal";
    if obj.is_instance_of::<PyFloat>() {
        return Ok(Scalar::Float(obj.extract()?));
    }
    if obj.is_instance_of::<PyString>() {
        return Err(type_error(EXPECTED));
    }
    extract_exact_decimal(obj, EXPECTED).map(Scalar::Exact)
}

/// Read an exact decimal (`int`, `decimal.Decimal` or decimal `str`).
pub(crate) fn extract_exact_decimal(
    obj: &Bound<'_, PyAny>,
    expected: &str,
) -> PyResult<rust_decimal::Decimal> {
    try_extract_exact_decimal(obj)?.ok_or_else(|| type_error(expected))
}

#[pymethods]
impl PyMoney {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.__init__")]
    #[new]
    #[pyo3(signature = (amount, currency, config=None))]
    #[pyo3(text_signature = "(amount, currency, config=None)")]
    fn new(
        amount: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        config: Option<PyRef<'_, PyFinstackConfig>>,
    ) -> PyResult<Self> {
        let ccy = extract_currency(currency)?;
        if crate::bindings::dataframe_utils::is_bool_scalar(amount)
            || (!amount.is_instance_of::<PyFloat>() && !amount.is_instance_of::<PyInt>())
        {
            return Err(type_error(
                "Money amount must be float or int; use Money.from_decimal for an exact Decimal",
            ));
        }
        if amount.is_instance_of::<PyInt>() {
            // An integer is exact: never round it through binary64.
            let exact = parse_decimal_text(&amount.str()?)?;
            return match config {
                Some(cfg) => Money::from_decimal_with_config(exact, ccy, &cfg.inner),
                None => Ok(Money::from_decimal(exact, ccy)),
            }
            .map(Self::from_inner)
            .map_err(core_to_py);
        }
        let amount: f64 = amount.extract()?;
        match config {
            Some(cfg) => Money::new_with_config(amount, ccy, &cfg.inner),
            None => Money::new(amount, ccy),
        }
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.zero")]
    #[classmethod]
    #[pyo3(text_signature = "($cls, currency)")]
    fn zero(_cls: &Bound<'_, PyType>, currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self::from_inner(Money::zero(extract_currency(currency)?)))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.from_decimal")]
    #[classmethod]
    #[pyo3(signature = (amount, currency, config=None))]
    fn from_decimal(
        _cls: &Bound<'_, PyType>,
        amount: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        config: Option<PyRef<'_, PyFinstackConfig>>,
    ) -> PyResult<Self> {
        let ccy = extract_currency(currency)?;
        let d = decimal_from_py(amount)?;
        match config {
            Some(cfg) => Money::from_decimal_with_config(d, ccy, &cfg.inner),
            None => Ok(Money::from_decimal(d, ccy)),
        }
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.amount_decimal")]
    #[getter]
    fn amount_decimal<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        decimal_to_py(py, self.inner.amount_decimal())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.currency")]
    #[getter]
    fn currency(&self, py: Python<'_>) -> PyResult<Py<PyCurrency>> {
        Py::new(py, PyCurrency::from_inner(self.inner.currency()))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.format_with")]
    #[pyo3(signature = (decimals=None, show_currency=None, group=None, rounding=None))]
    fn format_with(
        &self,
        decimals: Option<usize>,
        show_currency: Option<bool>,
        group: Option<&str>,
        rounding: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<String> {
        let rounding = rounding.map(extract_rounding_mode).transpose()?;
        let opts = FormatOpts::new(decimals, show_currency, group, rounding).map_err(core_to_py)?;
        Ok(self.inner.format_with(opts))
    }

    fn __repr__(&self) -> String {
        format!(
            "Money({}, '{}')",
            self.inner.amount_decimal(),
            self.inner.currency()
        )
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __hash__(&self) -> isize {
        let mut hasher = DefaultHasher::new();
        self.inner.amount_decimal().hash(&mut hasher);
        self.inner.currency().hash(&mut hasher);
        hasher.finish() as isize
    }

    fn __richcmp__(
        &self,
        other: Bound<'_, PyAny>,
        op: CompareOp,
        py: Python<'_>,
    ) -> PyResult<Py<PyAny>> {
        let Ok(rhs) = other.extract::<PyRef<'_, PyMoney>>() else {
            return Ok(py.NotImplemented());
        };
        match op {
            CompareOp::Eq => Ok((self.inner == rhs.inner).into_py_any(py)?),
            CompareOp::Ne => Ok((self.inner != rhs.inner).into_py_any(py)?),
            CompareOp::Lt | CompareOp::Le | CompareOp::Gt | CompareOp::Ge => {
                let ord = self.inner.checked_cmp(rhs.inner).map_err(core_to_py)?;
                Ok(op.matches(ord).into_py_any(py)?)
            }
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.convert_at_rate")]
    #[pyo3(text_signature = "(target, rate)")]
    fn convert_at_rate(
        &self,
        target: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let target = extract_currency(target)?;
        let rate = extract_exact_decimal(
            rate,
            "convert_at_rate rate must be int, str or decimal.Decimal; use convert_at_rate_f64 for a float",
        )?;
        self.inner
            .convert_at_rate(target, rate)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.convert_at_rate_f64")]
    #[pyo3(text_signature = "(target, rate)")]
    fn convert_at_rate_f64(
        &self,
        target: &Bound<'_, PyAny>,
        rate: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let target = extract_currency(target)?;
        if crate::bindings::dataframe_utils::is_bool_scalar(rate)
            || !rate.is_instance_of::<PyFloat>()
        {
            return Err(type_error("convert_at_rate_f64 rate must be a float"));
        }
        self.inner
            .convert_at_rate_f64(target, rate.extract()?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __add__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = extract_money(other)?;
        self.inner
            .checked_add(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __sub__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rhs = extract_money(other)?;
        self.inner
            .checked_sub(rhs)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __mul__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        self.scale_by(other)
    }

    fn __truediv__<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if let Ok(rhs) = other.extract::<PyRef<'_, PyMoney>>() {
            let ratio = self.inner.ratio(rhs.inner).map_err(core_to_py)?;
            return ratio.into_bound_py_any(py);
        }
        match extract_scalar(other)? {
            Scalar::Exact(divisor) => self.inner.checked_div(divisor),
            Scalar::Float(divisor) => self.inner.checked_div_f64(divisor),
        }
        .map(Self::from_inner)
        .map_err(core_to_py)?
        .into_bound_py_any(py)
    }

    fn __neg__(&self) -> Self {
        Self::from_inner(self.inner.checked_neg())
    }

    fn __abs__(&self) -> Self {
        Self::from_inner(self.inner.abs())
    }

    fn __float__(&self) -> f64 {
        self.inner.amount()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.round")]
    #[pyo3(text_signature = "($self, scale, mode)")]
    fn round(&self, scale: &Bound<'_, PyAny>, mode: &Bound<'_, PyAny>) -> PyResult<Self> {
        if crate::bindings::dataframe_utils::is_bool_scalar(scale)
            || !scale.is_instance_of::<PyInt>()
        {
            return Err(type_error("rounding scale must be an int"));
        }
        let requested: i64 = scale.extract()?;
        let scale = u32::try_from(requested).map_err(|_| {
            crate::errors::value_error(format!("rounding scale must be in 0..=28, got {requested}"))
        })?;
        self.inner
            .round(scale, extract_rounding_mode(mode)?)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    fn __radd__<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if let Ok(rhs) = other.extract::<PyRef<'_, PyMoney>>() {
            return rhs
                .inner
                .checked_add(self.inner)
                .map(Self::from_inner)
                .map_err(core_to_py)?
                .into_bound_py_any(py);
        }
        if !crate::bindings::dataframe_utils::is_bool_scalar(other)
            && other.is_instance_of::<PyInt>()
            && other.extract::<i64>().ok() == Some(0)
        {
            return self.clone().into_bound_py_any(py);
        }
        Ok(py.NotImplemented().into_bound(py))
    }

    fn __rmul__(&self, other: &Bound<'_, PyAny>) -> PyResult<Self> {
        self.scale_by(other)
    }

    // Note: `PyMoney` is `frozen`, so in-place ops are not provided.
    // Python's `+=`/`-=`/`*=`/`/=` will fall back to the non-in-place dunders
    // (`__add__`, etc.) and rebind the variable to a fresh `Money`.
}

crate::bindings::macros::py_getters!(PyMoney |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "Money.amount")]
    amount -> f64 = s.inner.amount();
});

wire_methods!(
    PyMoney,
    Money,
    "Money",
    module = "finstack_quant.core.money"
);

/// Register the `finstack_quant.core.money` submodule.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "money")?;
    module.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core.money", "__module__"),
    )?;
    module.add_class::<PyMoney>()?;

    let all = PyList::new(py, ["Money"])?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &module)?;

    Ok(())
}
