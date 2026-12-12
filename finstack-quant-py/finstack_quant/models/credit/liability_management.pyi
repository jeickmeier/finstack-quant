"""
Distressed-exchange hold-versus-tender economics and issuer LME analytics.

Examples
--------
>>> from finstack_quant.models.credit import liability_management
>>> analysis = liability_management.analyze_exchange_offer(
...     liability_management.ExchangeOffer(
...         old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
...     )
... )
>>> (analysis.delta_npv, analysis.tender_recommended)
(17.0, True)

"""

from __future__ import annotations

from typing import Any, Literal

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

__all__ = [
    "ExchangeOffer",
    "ExchangeOfferAnalysis",
    "LeverageImpact",
    "LmeAnalysis",
    "LmeTerms",
    "TENDER_RECOMMENDATION_HURDLE",
    "analyze_exchange_offer",
    "analyze_lme",
]

TENDER_RECOMMENDATION_HURDLE: float
"""Multiple of ``old_npv`` that ``tender_total`` must exceed for a tender
recommendation (``1.02``, i.e. a 2% pickup hurdle)."""

class ExchangeOffer:
    """
    Terms of a distressed exchange offer, from the creditor's side.

    Every amount is in one caller-defined monetary unit.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> offer = liability_management.ExchangeOffer(
    ...     old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
    ... )
    >>> offer.exchange_type
    'par_for_par'
    """

    def __init__(
        self,
        *,
        old_pv: float,
        new_pv: float,
        consent_fee: float,
        equity_sweetener_value: float,
        exchange_type: Literal["par_for_par", "discount", "uptier", "downtier"],
    ) -> None:
        """
        Build the offer terms by keyword.

        Parameters
        ----------
        old_pv : float
            Present value of the existing claim if it is not tendered, in the
            caller's monetary unit; finite and non-negative.
        new_pv : float
            Present value of the new instrument received on tendering, in the
            same unit as ``old_pv``.
        consent_fee : float
            Cash consent or early-tender fee paid to participating holders;
            ``0.0`` when there is none.
        equity_sweetener_value : float
            Estimated value of equity or warrants attached to the new
            instrument; ``0.0`` when there is none.
        exchange_type : str
            Offer structure, as the canonical snake_case label:
            ``par_for_par``, ``discount``, ``uptier`` or ``downtier``.

        Raises
        ------
        ValueError
            If ``exchange_type`` is not a recognised structure.
        """
        ...

    @property
    def old_pv(self) -> float:
        """
        Present value of the existing claim if it is not tendered.

        Returns
        -------
        float
            Present value of the existing claim if it is not tendered.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def new_pv(self) -> float:
        """
        Present value of the new instrument received on tendering.

        Returns
        -------
        float
            Present value of the new instrument received on tendering.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def consent_fee(self) -> float:
        """
        Cash consent or early-tender fee.

        Returns
        -------
        float
            Cash consent or early-tender fee.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def equity_sweetener_value(self) -> float:
        """
        Estimated value of attached equity or warrants.

        Returns
        -------
        float
            Estimated value of attached equity or warrants.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def exchange_type(self) -> str:
        """
        Offer structure: ``par_for_par``, ``discount``, ``uptier`` or ``downtier``.

        Returns
        -------
        str
            Offer structure: ``par_for_par``, ``discount``, ``uptier`` or ``downtier``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ExchangeOffer:
        """
        Deserialize a ``ExchangeOffer`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        ExchangeOffer
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``ExchangeOffer`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> value = liability_management.ExchangeOffer(
        ...     old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
        ... )
        >>> liability_management.ExchangeOffer.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class LmeTerms:
    """
    Terms of a liability management exercise, from the issuer's side.

    Amounts use one currency. A decimal fraction of 0.05 represents 5%.
    Supply only the fields of the chosen transaction.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> terms = liability_management.LmeTerms(
    ...     lme_type="tender_offer", notional=100.0, purchase_price_fraction=0.8, participation_fraction=1.0
    ... )
    >>> (terms.lme_type, terms.ebitda)
    ('tender_offer', None)
    """

    def __init__(
        self,
        *,
        lme_type: Literal["open_market_repurchase", "tender_offer", "amend_and_extend", "dropdown"],
        notional: float = ...,
        participation_fraction: float = ...,
        purchase_price_fraction: float = ...,
        fee_fraction: float = ...,
        asset_basis: str = ...,
        transfer_fraction: float = ...,
        ebitda: float | None = None,
    ) -> None:
        """
        Build the exercise terms by keyword.

        Parameters
        ----------
        lme_type : str
            Structure of the exercise, as the canonical snake_case label:
            ``open_market_repurchase``, ``tender_offer``, ``amend_and_extend``,
            or ``dropdown``.
        notional : float
            Positive face amount of the target debt. Required for every debt
            transaction and excluded for dropdowns.
        participation_fraction : float
            Share of principal participating after proration, in [0, 1].
            Required for debt transactions and excluded for dropdowns.
        purchase_price_fraction : float
            Positive price per unit of accepted par, required only for a
            repurchase or tender. A value of 1.05 represents a 5% premium.
        fee_fraction : float
            Nonnegative fee per unit of participating par, required only for
            amend-and-extend. A value of 0.02 represents a 2% fee.
        asset_basis : str
            Nonempty description of the assets subject to transfer,
            required only for a dropdown.
        transfer_fraction : float
            Share of the named asset basis transferred, in [0, 1].
            Required only for a dropdown.
        ebitda : float or None, optional
            Positive EBITDA in the currency of the debt. Omit for a
            dropdown or to skip the target leverage calculation.

        Raises
        ------
        ValueError
            If a field is missing, unknown, inappropriate to the selected
            transaction or outside the permitted range.
        """
        ...

    @property
    def lme_type(self) -> str:
        """
        Structure of the exercise as its snake_case label.

        Returns
        -------
        str
            Structure of the exercise as its snake_case label.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> float | None:
        """
        Read the face amount of the target debt.

        Returns
        -------
        float | None
            Amount in the input currency, unavailable for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def participation_fraction(self) -> float | None:
        """
        Read the participating share of target principal.

        Returns
        -------
        float | None
            Decimal fraction after proration, unavailable for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def purchase_price_fraction(self) -> float | None:
        """
        Read the cash price per unit of accepted par.

        Returns
        -------
        float | None
            Positive decimal fraction for a purchase or tender, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def fee_fraction(self) -> float | None:
        """
        Read the extension fee per unit of participating par.

        Returns
        -------
        float | None
            Nonnegative decimal fraction for amend-and-extend, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def asset_basis(self) -> str | None:
        """
        Read the denominator of the asset transfer.

        Returns
        -------
        str | None
            Asset description for a dropdown, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def transfer_fraction(self) -> float | None:
        """
        Read the transferred share of the named asset basis.

        Returns
        -------
        float | None
            Decimal fraction in [0, 1] for a dropdown, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def ebitda(self) -> float | None:
        """
        EBITDA in the notional's unit, or ``None``.

        Returns
        -------
        float | None
            EBITDA in the notional's unit, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> LmeTerms:
        """
        Deserialize a ``LmeTerms`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LmeTerms
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LmeTerms`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> value = liability_management.LmeTerms(
        ...     lme_type="tender_offer", notional=100.0, purchase_price_fraction=0.8, participation_fraction=1.0
        ... )
        >>> liability_management.LmeTerms.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class ExchangeOfferAnalysis(_FactoryOnly):
    """
    Hold-versus-tender economics of a distressed exchange offer.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> analysis = liability_management.analyze_exchange_offer(
    ...     liability_management.ExchangeOffer(
    ...         old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
    ...     )
    ... )
    >>> (analysis.delta_npv, analysis.tender_recommended)
    (17.0, True)

    """

    @property
    def exchange_type(self) -> str:
        """
        Return the canonical exchange structure for this analysis.

        Returns
        -------
        str
            One of ``par_for_par``, ``discount``, ``uptier``, ``downtier``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def old_npv(self) -> float:
        """
        Return the hold-out present value used in the comparison.

        Returns
        -------
        float
            Present value of the existing claim if it is not tendered.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def new_npv(self) -> float:
        """
        Return the present value of the new instrument offered.

        Returns
        -------
        float
            Present value received on tendering, excluding fees.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def consent_fee(self) -> float:
        """
        Return the cash consent or early-tender fee.

        Returns
        -------
        float
            Fee paid to participating holders, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def equity_sweetener_value(self) -> float:
        """
        Return the value of equity or warrants attached to the offer.

        Returns
        -------
        float
            Estimated sweetener value, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tender_total(self) -> float:
        """
        Return the total tender consideration.

        Returns
        -------
        float
            ``new_npv + consent_fee + equity_sweetener_value``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def delta_npv(self) -> float:
        """
        Return the NPV pickup from tendering.

        Returns
        -------
        float
            ``tender_total - old_npv``; negative when holding out wins.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def breakeven_recovery(self) -> float:
        """
        Return the hold-out recovery that matches the tender.

        Returns
        -------
        float
            Fraction of the hold-out present value, capped at ``1.0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tender_recommended(self) -> bool:
        """
        Return whether the offer clears the 2% tender hurdle.

        Returns
        -------
        bool
            True when ``tender_total > old_npv * 1.02``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export hold-versus-tender economics as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``exchange_type``, ``old_npv``, ``new_npv``,
            ``consent_fee``, ``equity_sweetener_value``, ``tender_total``,
            ``delta_npv``, ``breakeven_recovery``, and ``tender_recommended``.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export hold-versus-tender economics as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``exchange_type``, ``old_npv``, ``new_npv``,
            ``consent_fee``, ``equity_sweetener_value``, ``tender_total``,
            ``delta_npv``, ``breakeven_recovery``, and ``tender_recommended``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export hold-versus-tender economics as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``exchange_type``, ``old_npv``, ``new_npv``,
            ``consent_fee``, ``equity_sweetener_value``, ``tender_total``,
            ``delta_npv``, ``breakeven_recovery``, and ``tender_recommended``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export hold-versus-tender economics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``exchange_type``, ``old_npv``, ``new_npv``,
            ``consent_fee``, ``equity_sweetener_value``, ``tender_total``,
            ``delta_npv``, ``breakeven_recovery``, and ``tender_recommended``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> ExchangeOfferAnalysis:
        """
        Deserialize a ``ExchangeOfferAnalysis`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        ExchangeOfferAnalysis
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``ExchangeOfferAnalysis`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> value = liability_management.analyze_exchange_offer(
        ...     liability_management.ExchangeOffer(
        ...         old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
        ...     )
        ... )
        >>> liability_management.ExchangeOfferAnalysis.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

class LeverageImpact(_FactoryOnly):
    """
    Gross-leverage impact of a liability management exercise.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> impact = liability_management.analyze_lme(
    ...     liability_management.LmeTerms(
    ...         lme_type="open_market_repurchase",
    ...         notional=100.0,
    ...         purchase_price_fraction=0.70,
    ...         participation_fraction=0.50,
    ...         ebitda=20.0,
    ...     )
    ... ).leverage_impact
    >>> (impact.pre_leverage, impact.post_leverage)
    (5.0, 2.5)

    """

    @property
    def pre_total_debt(self) -> float:
        """
        Return gross debt of the target instrument before the exercise.

        Returns
        -------
        float
            Outstanding face amount, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def post_total_debt(self) -> float:
        """
        Return gross debt of the target instrument after the exercise.

        Returns
        -------
        float
            Face amount remaining once retired par is removed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pre_leverage(self) -> float:
        """
        Return gross debt over EBITDA before the exercise.

        Returns
        -------
        float
            Leverage as a multiple, so ``8.0`` reads as 8.0x.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def post_leverage(self) -> float:
        """
        Return gross debt over EBITDA after the exercise.

        Returns
        -------
        float
            Leverage as a multiple, so ``4.8`` reads as 4.8x.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def leverage_reduction(self) -> float:
        """
        Return the turns of leverage removed by the exercise.

        Returns
        -------
        float
            ``pre_leverage - post_leverage``, in turns.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LeverageImpact:
        """
        Deserialize a ``LeverageImpact`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LeverageImpact
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LeverageImpact`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> value = liability_management.analyze_lme(
        ...     liability_management.LmeTerms(
        ...         lme_type="tender_offer",
        ...         notional=100.0,
        ...         purchase_price_fraction=0.8,
        ...         participation_fraction=1.0,
        ...         ebitda=20.0,
        ...     )
        ... ).leverage_impact
        >>> liability_management.LeverageImpact.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export leverage impact as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export leverage impact as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export leverage impact as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export leverage impact as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class LmeAnalysis(_FactoryOnly):
    """
    Issuer-side economics of a liability management exercise.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> analysis = liability_management.analyze_lme(
    ...     liability_management.LmeTerms(
    ...         lme_type="open_market_repurchase",
    ...         notional=100.0,
    ...         purchase_price_fraction=0.70,
    ...         participation_fraction=0.50,
    ...     )
    ... )
    >>> (analysis.notional_reduction, analysis.discount_capture)
    (50.0, 15.0)

    """

    @property
    def lme_type(self) -> str:
        """
        Return the canonical LME structure for this analysis.

        Returns
        -------
        str
            One of ``open_market_repurchase``, ``tender_offer``,
            ``amend_and_extend``, ``dropdown``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cost(self) -> float:
        """
        Return the cash paid by the issuer.

        Returns
        -------
        float
            Repurchase consideration or consent fees, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def notional_reduction(self) -> float:
        """
        Return the face amount retired by the exercise.

        Returns
        -------
        float
            Par extinguished; zero for amend-and-extend and dropdowns.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def discount_capture(self) -> float:
        """
        Return the discount captured by the issuer.

        Returns
        -------
        float
            ``notional_reduction - cost``, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def discount_capture_fraction(self) -> float | None:
        """
        Return the discount captured as a fraction of par retired.

        Returns
        -------
        float | None
            One minus the purchase price fraction. Negative for a premium
            and unavailable when no par is retired.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def remaining_holder_impact_fraction(self) -> float:
        """
        Return the share transferred from the named asset basis.

        Returns
        -------
        float
            Decimal share in [0, 1] for a dropdown and zero otherwise.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def leverage_impact(self) -> LeverageImpact | None:
        """
        Return the gross-leverage block, when EBITDA was supplied.

        Returns
        -------
        LeverageImpact or None
            None when no positive EBITDA was provided.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export issuer-side LME economics as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``lme_type``, ``cost``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``remaining_holder_impact_fraction``,
            ``pre_total_debt``, ``post_total_debt``, ``pre_leverage``, ``post_leverage``,
            and ``leverage_reduction`` (null float64 values when EBITDA is omitted).

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export issuer-side LME economics as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``lme_type``, ``cost``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``remaining_holder_impact_fraction``,
            and flattened nullable float64 leverage columns.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export issuer-side LME economics as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``lme_type``, ``cost``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``remaining_holder_impact_fraction``,
            and flattened nullable leverage columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export issuer-side LME economics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``lme_type``, ``cost``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``remaining_holder_impact_fraction``,
            and flattened nullable leverage columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> LmeAnalysis:
        """
        Deserialize a ``LmeAnalysis`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LmeAnalysis
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LmeAnalysis`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> value = liability_management.analyze_lme(
        ...     liability_management.LmeTerms(
        ...         lme_type="tender_offer", notional=100.0, purchase_price_fraction=0.8, participation_fraction=1.0
        ...     )
        ... )
        >>> liability_management.LmeAnalysis.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

def analyze_exchange_offer(offer: ExchangeOffer) -> ExchangeOfferAnalysis:
    """
    Compare hold-versus-tender economics for a distressed exchange offer.

    Parameters
    ----------
    offer : ExchangeOffer
        The hold-out and new-instrument present values, consent fee and
        equity sweetener (one monetary unit) and the offer structure.

    Returns
    -------
    ExchangeOfferAnalysis
        Tender total, NPV pickup, breakeven recovery, and the tender
        recommendation against the 2% hurdle.

    Raises
    ------
    ValueError
        If an amount is negative or non-finite.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> offer = liability_management.ExchangeOffer(
    ...     old_pv=60.0, new_pv=75.0, consent_fee=2.0, equity_sweetener_value=0.0, exchange_type="par_for_par"
    ... )
    >>> liability_management.analyze_exchange_offer(offer).tender_total
    77.0

    """
    ...

def analyze_lme(terms: LmeTerms | dict[str, Any]) -> LmeAnalysis:
    """
    Compute discount capture and leverage impact for an LME transaction.

    Parameters
    ----------
    terms : LmeTerms or dict
        Validated issuer terms or a dictionary with the same transaction
        tag and fields. Use decimal fractions for participation, cash
        price, extension fee and asset transfer.

    Returns
    -------
    LmeAnalysis
        Cash cost, par retired, signed discount and optional target
        leverage. The discount fraction is unavailable without retirement.

    Raises
    ------
    ValueError
        If the tagged fields are missing, unknown, invalid for the
        selected transaction or produce unrepresentable amounts.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> terms = liability_management.LmeTerms(
    ...     lme_type="open_market_repurchase", notional=100.0, purchase_price_fraction=0.70, participation_fraction=0.50
    ... )
    >>> liability_management.analyze_lme(terms).discount_capture
    15.0

    """
    ...
