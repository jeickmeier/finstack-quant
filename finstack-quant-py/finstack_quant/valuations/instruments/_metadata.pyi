"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/metadata.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant.core.currency import Currency

def metric_metadata(keys: list[str]) -> list[dict[str, Any]]:
    """
    Describe canonical metric keys using Rust-owned units and coordinates.

    Parameters
    ----------
    keys : list[str]
        Canonical scalar or qualified wire keys; input order and duplicates
        are retained and qualified coordinates require the native composite
        escaping. Custom names are accepted, with a unit only when Rust declares
        one; one the standard registry holds gets the group ``"Instrument Specific"``, any
        other gets no group.

    Returns
    -------
    list[dict[str, Any]]
        One record per key with ``key``, ``metric``, ``components`` (decoded
        coordinate labels in original order), ``coordinates`` (for each label,
        the ``group`` and numeric ``value``, a tenor in years or a decimal
        strike, that order it on its axis), ``unit`` (canonical unit family
        string), ``group`` (native display group or ``None``) and
        ``bucketed``. Declared ``normalization`` and ``denominator`` describe
        the economic scale. Look up contract-specific overrides by instrument
        type in ``by_instrument`` for ``futures_price`` and per-100 prices.
        Bonds quote per 100 initial face and structured credit per 100 current face.
        No price or FX conversion is applied.

    Raises
    ------
    ValueError
        If a key uses malformed or obsolete composite encoding.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import metric_metadata
    >>> metric_metadata(["ytm"])[0]["unit"]
    'decimal'
    """
    ...

def tranche_solve_field_units() -> dict[str, Any]:
    """
    Units of the tranche break-even CDR, discount margin and OAS results.

    Those solvers document their units in prose: the two scalars are decimals
    (``0.0125`` = 125 bp) and ``OasResult`` prices are percent of the tranche's
    current balance. Values are never rescaled.

    Returns
    -------
    dict[str, Any]
        ``breakeven_cdr`` and ``discount_margin``, each one record of ``field``,
        ``label`` and ``source``, and ``oas``, one such record per ``OasResult``
        field in struct order.

    Notes
    -----
    This function does not raise.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import tranche_solve_field_units
    >>> tranche_solve_field_units()["breakeven_cdr"]["label"]
    'decimal'
    """
    ...

def bond_quote_set_field_units(currency: str | Currency) -> list[dict[str, str]]:
    """
    Units of the :class:`BondQuoteSet` fields, in struct order, the one place a host reads them from.

    The set mixes currency prices, a percent-of-par price and decimal yields and
    spreads. Each field with a metric states that metric's unit, and
    ``clean_price_pct``, which has none, states its quote convention. Values are never
    rescaled.

    Parameters
    ----------
    currency : str | Currency
        Currency of the bond whose set is being labelled, an ISO-4217 code in any ASCII
        case or a ``Currency``. It names the unit of ``clean_price_currency`` and
        ``dirty_price_currency``.

    Returns
    -------
    list[dict[str, str]]
        One record per field: ``field``, its wire name; ``label``, its unit text; and
        ``source``, the Rust field the unit is documented on.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import bond_quote_set_field_units
    >>> [(unit["field"], unit["label"]) for unit in bond_quote_set_field_units("USD")][:4]
    [('clean_price_currency', 'USD'), ('clean_price_pct', '% of par'), ('dirty_price_currency', 'USD'), ('ytm', 'decimal')]
    """
    ...

def equity_metrics_field_units(currency: str | Currency) -> dict[str, Any]:
    """
    Units of the :class:`EquityMetrics` fields, the one place a host reads them from.

    The IRR is an annual decimal, the MOIC a multiple of the invested amount, the NAV
    a percent of the equity's current balance and cash-on-cash a decimal share of the
    invested amount. Values are never rescaled.

    Parameters
    ----------
    currency : str | Currency
        Currency of the result being labelled, an ISO-4217 code in any ASCII case or
        a ``Currency``. It names the unit of ``invested``.

    Returns
    -------
    dict[str, Any]
        One record of ``field``, ``label`` and ``source`` each for ``invested``,
        ``irr``, ``moic``, ``nav_pct`` and ``cash_on_cash``, and ``purchase_price``
        for the ``purchase_price_pct`` argument of ``equity_metrics``: percent of
        current balance, omitted means par.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import equity_metrics_field_units
    >>> equity_metrics_field_units("USD")["invested"]["label"]
    'USD'
    """
    ...

def pool_report_field_units(currency: str | Currency) -> dict[str, Any]:
    """
    Units of the :class:`PoolReport` fields, the one place a host reads them from.

    ``PoolStats`` mixes a decimal coupon, a basis-point spread and a
    percent-point defaulted share. Values are never rescaled.

    Parameters
    ----------
    currency : str | Currency
        Base currency of the pool being labelled, an ISO-4217 code in any ASCII
        case or a ``Currency``. It names the unit of ``total_balance``,
        ``undrawn_commitment`` and each row's ``balance``.

    Returns
    -------
    dict[str, Any]
        ``total_balance`` and ``warf``, each one record of ``field``, ``label``
        and ``source``; ``stats``, one such record per ``PoolStats`` field in
        struct order; and ``concentration``, one per numeric
        ``PoolConcentrationEntry`` field in struct order.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import pool_report_field_units
    >>> units = pool_report_field_units("USD")
    >>> {row["field"]: row["label"] for row in units["stats"]}["weighted_avg_spread_bp"]
    'bp'
    """
    ...

def scenario_table_field_units(currency: str | Currency) -> dict[str, Any]:
    """
    Units of the :class:`ScenarioTable` cell fields, the one place a host reads them from.

    Rates are decimals, the price is a clean percent of the tranche's current balance
    and the writedown is in currency units. Values are never rescaled.

    Parameters
    ----------
    currency : str | Currency
        ``ScenarioTable.currency`` of the table being labelled, an ISO-4217 code
        in any ASCII case or a ``Currency``. It names the unit of ``writedown``.

    Returns
    -------
    dict[str, Any]
        ``axes``, one record of ``field``, ``label`` and ``source`` per swept
        input (``cpr``, ``cdr``, ``severity``); and ``measures``, one such record
        per reported measure (``price``, ``wal``, ``writedown``), each in struct
        order.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import scenario_table_field_units
    >>> units = scenario_table_field_units("USD")
    >>> {row["field"]: row["label"] for row in units["measures"]}["wal"]
    'years'
    """
    ...

def simulation_field_units(currency: str | Currency) -> dict[str, Any]:
    """
    Units of a structured-credit simulation's charted series, the one place a host reads them from.

    Coverage ratios, triggers and cushions are in times covered, credit enhancement
    is a decimal share of the collateral and excess spread an annual decimal of the opening pool
    balance. Values are never rescaled.

    Parameters
    ----------
    currency : str | Currency
        Deal currency of the simulation being labelled, an ISO-4217 code in any
        ASCII case or a ``Currency``. It names the unit of ``diverted_cash``.

    Returns
    -------
    dict[str, Any]
        ``coverage_tests``, one record of ``field``, ``label`` and ``source`` per
        numeric coverage-test field (``ratio``, ``trigger_level``, ``cushion``) in
        struct order; and one such record each for ``diverted_cash``,
        ``credit_enhancement`` and ``excess_spread``.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import simulation_field_units
    >>> simulation_field_units("USD")["diverted_cash"]["label"]
    'USD'
    """
    ...

def tranche_metric_field_units(currency: str | Currency) -> list[dict[str, str]]:
    """
    Units of the scalar ``TrancheMetrics`` fields, in struct order.

    ``TrancheMetrics`` documents these units in prose and does not state them
    on the wire. Values are never rescaled.

    Parameters
    ----------
    currency : str | Currency
        ISO-4217 code of the result's ``TrancheMetrics.currency``; it names the
        unit of ``pv``, ``accrued`` and ``cs01``.

    Returns
    -------
    list[dict[str, str]]
        One ``{"field", "label", "source"}`` record per scalar field: the wire
        field name, its unit text and the Rust field that documents it.
        ``tranche_id``, ``currency`` and the ``metrics`` map are not listed.

    Raises
    ------
    ValueError
        If ``currency`` is not a recognized ISO-4217 code.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import tranche_metric_field_units
    >>> tranche_metric_field_units("USD")[0]["label"]
    'USD'
    """
    ...
