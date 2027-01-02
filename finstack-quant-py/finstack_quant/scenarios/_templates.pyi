"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/templates.rs``."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from finstack_quant.scenarios._operation_spec.kinds import CurveKind
from finstack_quant.scenarios._operation_spec.spec import OperationSpec
from finstack_quant.scenarios._spec import ScenarioSpec, ScenarioValidationReport, TemplateMetadata

def compose_scenarios(result_id: str, specs: list[ScenarioSpec]) -> ScenarioSpec:
    """
    Merge multiple scenario specs using the scenario engine composer.

    Specs are stably sorted by ascending ``priority`` (equal priorities keep
    input order) and their operations concatenated in that order. Every input
    must use the same ``resolution_mode``.

    Each input remains a block, including previously composed inputs.
    The result takes the lowest priority or zero for an empty reference case.

    Parameters
    ----------
    result_id : str
        Exact nonblank identifier to store on the composed scenario.
    specs : list[ScenarioSpec]
        Typed scenario specifications to compose; execution order is determined
        by each spec's ``priority``, not by list position.

    Returns
    -------
    ScenarioSpec
        Typed composed scenario specification.

    Raises
    ------
    ValueError
        If the identifier is blank, modes differ, validation fails, or a roll conflicts with another operation.

    Examples
    --------
    >>> from finstack_quant.scenarios import compose_scenarios
    >>> compose_scenarios("base", []).operations
    []
    """
    ...

def validate_scenario_spec_json(json: str) -> ScenarioValidationReport:
    """Check scenario structure and report its diagnostics without applying it.

    Parameters
    ----------
    json : str
        Scenario JSON text in the canonical ScenarioSpec shape.

    Returns
    -------
    ScenarioValidationReport
        Structural errors, instrument requirements, and operation count.

    Raises
    ------
    ValueError
        If scenario JSON cannot be decoded into the canonical shape.
    TypeError
        If the input is not a string.

    Examples
    --------
    >>> from finstack_quant.scenarios import validate_scenario_spec_json
    >>> validate_scenario_spec_json('{"id":"","operations":[]}').valid
    False
    """
    ...

def list_builtin_template_metadata() -> list[TemplateMetadata]:
    """
    Return typed metadata for all built-in templates.

    Returns
    -------
    list[TemplateMetadata]
        Metadata in deterministic registry order.

    Raises
    ------
    ValueError
        If the built-in template catalog cannot be loaded or validated.

    Examples
    --------
    >>> from finstack_quant.scenarios import list_builtin_template_metadata
    >>> list_builtin_template_metadata()[0].id
    'gfc_2008'
    """
    ...

def builtin_template_table() -> ArrowTable:
    """
    Tabulate the built-in event-inspired stress templates, one row each.

    Returns
    -------
    ArrowTable
        Rows in registry order with columns ``id``, ``classification``, ``name``,
        ``event_date`` (date of the historical event), ``severity``
        (``mild``, ``moderate`` or ``severe``), ``asset_classes`` and
        ``tags`` (comma-separated labels), ``components`` (comma-separated
        component template ids, empty for an atomic template) and
        ``description``.

    Raises
    ------
    ValueError
        If an embedded template fails to load or validate.

    Examples
    --------
    >>> from finstack_quant.scenarios import builtin_template_table
    >>> builtin_template_table().to_pandas()["id"].iloc[0]
    'gfc_2008'
    """
    ...

def build_from_template(template_id: str) -> ScenarioSpec:
    """
    Instantiate a ``ScenarioSpec`` from a built-in template.

    Parameters
    ----------
    template_id : str
        Registry key for the template.

    Returns
    -------
    ScenarioSpec
        Stylized stress with the complete ordered component list, document
        identity and effective market bindings in its template lineage.

    Raises
    ------
    KeyError
        If ``template_id`` is not found in the registry.
    ValueError
        If the built-in template catalog cannot be loaded or validated.

    Examples
    --------
    >>> from finstack_quant.scenarios import build_from_template
    >>> build_from_template("gfc_2008").id
    'gfc_2008'
    """
    ...

def build_template_component(template_id: str, component_id: str) -> ScenarioSpec:
    """
    Build a single component spec from a composite template.

    Parameters
    ----------
    template_id : str
        Parent template identifier.
    component_id : str
        Component key inside the template.

    Returns
    -------
    ScenarioSpec
        Typed component scenario specification.

    Raises
    ------
    KeyError
        If ``template_id`` or ``component_id`` is not found.
    ValueError
        If the built-in template catalog cannot be loaded or validated.

    Examples
    --------
    >>> from finstack_quant.scenarios import build_template_component
    >>> component = build_template_component("gfc_2008", "gfc_2008_rates")
    >>> component.id
    'gfc_2008_rates'
    """
    ...

def parallel_bp_many(
    curve_kind: CurveKind | str,
    curve_ids: list[str],
    bp: float,
    discount_curve_id: str | None = None,
) -> list[OperationSpec]:
    """Expand a parallel shift into one operation per curve identifier.

    Parameters
    ----------
    curve_kind : CurveKind | str
        Typed family or canonical discount, forward, hazard_intensity, par_cds or inflation
        family. Commodity curves take percentage shocks and are rejected.
    curve_ids : list[str]
        Identifiers in execution order; an empty list produces no operations.
    bp : float
        Additive rate basis points.
    discount_curve_id : str | None, default None
        ParCDS discount curve copied onto each operation; required with the
        ``"par_cds"`` family and rejected for every other family.

    Returns
    -------
    list[OperationSpec]
        One operation per curve in the supplied order.

    Raises
    ------
    ValueError
        If the curve family is unsupported (including commodity), a
        discount curve is given with a family other than ``"par_cds"``, bp
        is non-finite, or an identifier is invalid.
    TypeError
        If identifiers are not strings or bp is not numeric.

    Examples
    --------
    >>> from finstack_quant.scenarios import parallel_bp_many
    >>> len(parallel_bp_many("discount", ["USD-OIS", "EUR-OIS"], 25.0))
    2
    """
    ...
