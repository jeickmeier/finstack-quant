"""Stub declarations mirroring ``finstack-quant-py/src/bindings/margin/types/enums.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.margin._types.csa import CsaSpec

class ImCollateralResult(_FactoryOnly):
    """One-way IM account with gross model risk and contractual transfer separated.

    Obtain this immutable result from CsaSpec.apply_im_terms. IM remains separate
    from VM; segregation requires custody without reuse to meet VM obligations.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.margin import CsaSpec
    >>> terms = {
    ...     "methodology": "simm",
    ...     "mpor_days": 10,
    ...     "threshold": Money(1000, "USD"),
    ...     "mta": Money(100, "USD"),
    ...     "segregated": True,
    ... }
    >>> csa = CsaSpec.usd_regulatory("USD-OIS").to_builder().im_params(terms).build()
    >>> result = csa.apply_im_terms(2000.0, 950.0)
    >>> result.required_collateral.amount, result.transfer.amount, result.segregated
    (1000.0, 0.0, True)
    """

    @staticmethod
    def from_json(json: str) -> ImCollateralResult:
        """Restore a one-way IM collateral result from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        ImCollateralResult
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.margin import ImCollateralResult
        >>> from finstack_quant.margin import CsaSpec
        >>> result = CsaSpec.usd_regulatory("USD-OIS").apply_im_terms(2000.0, 950.0)
        >>> str(ImCollateralResult.from_json(result.to_json()).gross_initial_margin.currency)
        'USD'
        """
        ...

    def to_json(self) -> str:
        """Serialize a one-way IM collateral result to its canonical JSON document.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Supply the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and the encoded arguments it accepts.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @property
    def gross_initial_margin(self) -> Money:
        """Exact gross model IM before terms.

        Returns
        -------
        Money
            Exact gross model IM before terms.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def required_collateral(self) -> Money:
        """Exact target balance after the CSA threshold.

        Returns
        -------
        Money
            Exact target balance after the CSA threshold.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def current_collateral(self) -> Money:
        """Exact existing IM balance.

        Returns
        -------
        Money
            Exact existing IM balance.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def transfer(self) -> Money:
        """Exact signed transfer: positive posts, negative returns; zero below MTA.

        Returns
        -------
        Money
            Exact signed transfer: positive posts, negative returns; zero below MTA.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def segregated(self) -> bool:
        """Whether required IM must be segregated without reuse for VM.

        Returns
        -------
        bool
            Whether required IM must be segregated without reuse for VM.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the IM account as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``gross_initial_margin``, ``required_collateral``,
        ``current_collateral``, ``transfer``, ``segregated``, ``currency``.
        The four amounts are floats in ``currency``; ``transfer`` is positive
        when we post more and negative when excess is returned.

        Returns
        -------
        ArrowTable
            One row describing the IM account.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the IM account as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.margin import CsaSpec
        >>> row = CsaSpec.usd_regulatory("USD-OIS").apply_im_terms(60_000_000.0, 0.0).to_pandas().iloc[0]
        >>> (float(row.required_collateral), float(row.transfer), row.currency)
        (10000000.0, 10000000.0, 'USD')
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the IM account as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the IM account as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row with the columns of :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str: ...

class ImMethodology(_FactoryOnly):
    """
    Initial margin calculation methodology.

    Immutable, hashable enum-style type with ``UPPER_CASE`` class constants
    and :meth:`from_name`.

    Examples
    --------
    >>> ImMethodology.from_name("simm")
    ImMethodology.SIMM
    """

    HAIRCUT: ImMethodology
    """Haircut-based IM (repos and securities financing)."""
    SIMM: ImMethodology
    """ISDA SIMM (sensitivities-based, OTC derivatives)."""
    SCHEDULE: ImMethodology
    """BCBS-IOSCO regulatory schedule approach."""
    CLEARING_HOUSE: ImMethodology
    """Clearing house (CCP-specific) methodology."""

    @classmethod
    def from_name(cls, name: str) -> ImMethodology:
        """
        Parse the lower-case wire label (e.g. ``"simm"``, ``"schedule"``).

        Parameters
        ----------
        name : str
            Lower-case wire label: ``"simm"``, ``"schedule"``, ``"haircut"``
            or ``"clearing_house"``. Other spellings
            such as ``"SIMM"`` are rejected.

        Returns
        -------
        ImMethodology
            Parsed methodology.

        Raises
        ------
        ValueError
            If the string is not recognized.

        Examples
        --------
        >>> ImMethodology.from_name("schedule")
        ImMethodology.SCHEDULE
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[ImMethodology], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[ImMethodology], str]]
            ``getattr``, ``ImMethodology``, and the constant name for this variant.
        """
        ...

class MarginTenor(_FactoryOnly):
    """
    How often variation margin is exchanged under the CSA.

    Examples
    --------
    >>> MarginTenor.DAILY
    MarginTenor.DAILY
    >>> str(MarginTenor.DAILY)
    'daily'
    """

    DAILY: MarginTenor
    """Daily margin calls (standard for OTC derivatives post-2016)."""
    WEEKLY: MarginTenor
    """Weekly variation-margin call frequency."""
    MONTHLY: MarginTenor
    """Monthly variation-margin call frequency."""
    ON_DEMAND: MarginTenor
    """Margin calls issued when a threshold breach is observed, not on a calendar."""

    @classmethod
    def from_name(cls, name: str) -> MarginTenor:
        """
        Parse this variant from its canonical name string.

        Parameters
        ----------
        name : str
            Lower-case wire label: ``"daily"``, ``"weekly"``, ``"monthly"``
            or ``"on_demand"``. Other spellings are rejected.

        Returns
        -------
        MarginTenor
            Parsed tenor.

        Raises
        ------
        ValueError
            If the string is not recognized.

        Examples
        --------
        >>> MarginTenor.from_name("daily")
        MarginTenor.DAILY
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[MarginTenor], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[MarginTenor], str]]
            ``getattr``, ``MarginTenor``, and the constant name for this variant.
        """
        ...

class MarginCallType(_FactoryOnly):
    """
    Direction of a variation-margin call: paid (post) or received (collect).

    This is the ``call_type`` column of ``VmCalculator.generate_margin_calls``.
    :meth:`from_name` parses the lower-case wire label and ``str()`` renders it.

    Examples
    --------
    >>> MarginCallType.VARIATION_MARGIN_POST
    MarginCallType.VARIATION_MARGIN_POST
    """

    VARIATION_MARGIN_POST: MarginCallType
    """Variation margin paid by the desk, including collateral returned."""
    VARIATION_MARGIN_COLLECT: MarginCallType
    """Variation margin received by the desk, including collateral returned to it."""

    @classmethod
    def from_name(cls, name: str) -> MarginCallType:
        """
        Parse the lower-case wire label.

        Parameters
        ----------
        name : str
            ``"variation_margin_post"`` or ``"variation_margin_collect"``.
            Other spellings are rejected.

        Returns
        -------
        MarginCallType
            Parsed call type.

        Raises
        ------
        ValueError
            If the string is not one of the wire labels.

        Examples
        --------
        >>> MarginCallType.from_name("variation_margin_collect")
        MarginCallType.VARIATION_MARGIN_COLLECT
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[MarginCallType], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[MarginCallType], str]]
            ``getattr``, ``MarginCallType``, and the constant name for this variant.
        """
        ...

class ClearingStatus(_FactoryOnly):
    """
    Clearing status for OTC derivatives.

    Parameters
    ----------
    (Use ``bilateral()`` or ``cleared()``.)

    Returns
    -------
    ClearingStatus
        Bilateral or cleared status.

    Examples
    --------
    >>> ClearingStatus.cleared("LCH").is_cleared
    True
    """

    @staticmethod
    def from_json(json: str) -> ClearingStatus:
        """Restore the bilateral or centrally cleared status from canonical JSON.

        A cleared status retains its supplied central counterparty identifier.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`.

        Returns
        -------
        ClearingStatus
            Restored the bilateral or centrally cleared status with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.margin import ClearingStatus
        >>> ClearingStatus.from_json('"bilateral"').is_bilateral
        True
        >>> ClearingStatus.from_json('{"cleared":{"ccp":"LCH"}}') == ClearingStatus.cleared("LCH")
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the bilateral or centrally cleared status using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @staticmethod
    def bilateral() -> ClearingStatus:
        """
        Bilateral (uncleared) trade governed by CSA.

        Returns
        -------
        ClearingStatus
            Bilateral status.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> ClearingStatus.bilateral().is_bilateral
        True
        """
        ...

    @staticmethod
    def cleared(ccp: str) -> ClearingStatus:
        """
        Trade cleared through a CCP.

        Parameters
        ----------
        ccp : str
            Clearing house identifier.

        Returns
        -------
        ClearingStatus
            Cleared status with CCP id.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> ClearingStatus.cleared("LCH").is_cleared
        True
        """
        ...

    @staticmethod
    def cleared_partitioned(
        ccp: str,
        *,
        clearing_member_id: str | None = None,
        account_id: str | None = None,
        service_id: str | None = None,
    ) -> ClearingStatus:
        """
        Trade cleared through a CCP with optional member, account, and service partitions.

        Parameters
        ----------
        ccp : str
            Central counterparty identifier (for example ``"LCH"`` or ``"CME"``).
        clearing_member_id : str | None, optional
            Clearing member identifier scoping the cleared account.
        account_id : str | None, optional
            Clearing account identifier (for example house versus segregated client).
        service_id : str | None, optional
            CCP clearing service identifier (for example ``"SwapClear"``).

        Returns
        -------
        ClearingStatus
            Cleared status carrying the supplied partition metadata.

        Notes
        -----
        This factory does not raise; it returns a new instance.

        Examples
        --------
        >>> cs = ClearingStatus.cleared_partitioned("LCH", account_id="HOUSE", service_id="SwapClear")
        >>> (cs.ccp, cs.account_id, cs.service_id)
        ('LCH', 'HOUSE', 'SwapClear')
        """
        ...

    @property
    def ccp(self) -> str | None:
        """
        CCP identifier when cleared, or ``None`` when bilateral.

        Returns
        -------
        str | None
            Central counterparty identifier, or ``None`` for bilateral trades.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def clearing_member_id(self) -> str | None:
        """
        Clearing member identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Clearing member identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def account_id(self) -> str | None:
        """
        Clearing account identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Clearing account identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def service_id(self) -> str | None:
        """
        CCP clearing service identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Clearing service identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_bilateral(self) -> bool:
        """
        Whether this is a bilateral trade.

        Returns
        -------
        bool
            True if bilateral.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> ClearingStatus.bilateral().is_bilateral
        True
        """
        ...

    @property
    def is_cleared(self) -> bool:
        """
        Whether this is a cleared trade.

        Returns
        -------
        bool
            True if cleared.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> ClearingStatus.cleared("CCP").is_cleared
        True
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...

class CollateralAssetClass(_FactoryOnly):
    """
    Collateral asset class per BCBS-IOSCO standards.

    Examples
    --------
    >>> CollateralAssetClass.CASH.standard_haircut()
    0.0
    """

    CASH: CollateralAssetClass
    """Eligible-collateral class for cash balances."""
    GOVERNMENT_BONDS: CollateralAssetClass
    """Eligible-collateral class for government bonds."""
    AGENCY_BONDS: CollateralAssetClass
    """Eligible-collateral class for agency (GSE) bonds."""
    COVERED_BONDS: CollateralAssetClass
    """Eligible-collateral class for covered bonds."""
    CORPORATE_BONDS: CollateralAssetClass
    """Eligible-collateral class for corporate bonds."""
    EQUITY: CollateralAssetClass
    """Eligible-collateral class for listed equity."""
    GOLD: CollateralAssetClass
    """Eligible-collateral class for allocated gold."""
    MUTUAL_FUNDS: CollateralAssetClass
    """Eligible-collateral class for mutual-fund shares."""

    @classmethod
    def from_name(cls, name: str) -> CollateralAssetClass:
        """
        Parse this variant from its canonical name string.

        Parameters
        ----------
        name : str
            Lower-case wire label: ``"cash"``, ``"government_bonds"``,
            ``"agency_bonds"``, ``"covered_bonds"``, ``"corporate_bonds"``,
            ``"equity"``, ``"gold"`` or ``"mutual_funds"``.

        Returns
        -------
        CollateralAssetClass
            Parsed class.

        Raises
        ------
        ValueError
            If not recognized.

        Examples
        --------
        >>> CollateralAssetClass.from_name("cash")
        CollateralAssetClass.CASH
        """
        ...

    def standard_haircut(self) -> float:
        """
        BCBS-IOSCO standard haircut for this asset class.

        Returns
        -------
        float
            Haircut as decimal.

        Raises
        ------
        ValueError
            If the embedded registry has no entry for this asset class.

        Examples
        --------
        >>> CollateralAssetClass.CASH.standard_haircut()
        0.0
        """
        ...

    def fx_addon(self) -> float:
        """
        FX haircut add-on for currency mismatch.

        Returns
        -------
        float
            Add-on as decimal.

        Raises
        ------
        ValueError
            If the embedded registry has no entry for this asset class.

        Examples
        --------
        >>> isinstance(CollateralAssetClass.CASH.fx_addon(), float)
        True
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[type[CollateralAssetClass], str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[type[CollateralAssetClass], str]]
            ``getattr``, ``CollateralAssetClass``, and the constant name for this variant.
        """
        ...

class NettingSetId(_FactoryOnly):
    """
    Identifies a margin netting set.

    Immutable, hashable and comparable, so an id can key a dict or group a
    DataFrame; ``to_json`` / ``from_json`` and pickle round-trip the wire form.

    Parameters
    ----------
    (Use ``bilateral`` or ``cleared`` factories.)

    Returns
    -------
    NettingSetId
        Netting set key.

    Examples
    --------
    >>> NettingSetId.bilateral("CPTY", "CSA1").counterparty_id
    'CPTY'
    """

    @staticmethod
    def bilateral(counterparty_id: str, csa_id: str) -> NettingSetId:
        """
        Create a bilateral netting set.

        Parameters
        ----------
        counterparty_id : str
            Counterparty identifier.
        csa_id : str
            CSA agreement identifier.

        Returns
        -------
        NettingSetId
            Bilateral netting set id.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> NettingSetId.bilateral("A", "CSA").is_cleared
        False
        """
        ...

    @staticmethod
    def cleared(ccp_id: str) -> NettingSetId:
        """
        Create a cleared netting set.

        Parameters
        ----------
        ccp_id : str
            Central counterparty identifier.

        Returns
        -------
        NettingSetId
            Cleared netting set id.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> NettingSetId.cleared("LCH").is_cleared
        True
        """
        ...

    @staticmethod
    def cleared_partitioned(
        ccp_id: str,
        *,
        clearing_member_id: str | None = None,
        account_id: str | None = None,
        service_id: str | None = None,
    ) -> NettingSetId:
        """
        Create a cleared netting set with explicit member, account, and service partitions.

        Parameters
        ----------
        ccp_id : str
            Central counterparty identifier (for example ``"LCH"`` or ``"ICE"``).
        clearing_member_id : str | None, optional
            Clearing member identifier.
        account_id : str | None, optional
            Account identifier (for example house versus client).
        service_id : str | None, optional
            Clearing service identifier (for example ``"SwapClear"``).

        Returns
        -------
        NettingSetId
            Partitioned cleared netting set id.

        Notes
        -----
        This factory does not raise; it returns a new instance.

        Examples
        --------
        >>> ns = NettingSetId.cleared_partitioned("LCH", clearing_member_id="CM1", account_id="HOUSE")
        >>> (ns.ccp_id, ns.clearing_member_id, ns.account_id)
        ('LCH', 'CM1', 'HOUSE')
        """
        ...

    @property
    def clearing_member_id(self) -> str | None:
        """
        Clearing member identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Clearing member identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def account_id(self) -> str | None:
        """
        Account identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Account identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def service_id(self) -> str | None:
        """
        Clearing service identifier when cleared and set, otherwise ``None``.

        Returns
        -------
        str | None
            Clearing service identifier, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def is_cleared(self) -> bool:
        """
        Whether this is a cleared netting set.

        Returns
        -------
        bool
            True if cleared.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> NettingSetId.cleared("CCP").is_cleared
        True
        """
        ...

    @property
    def counterparty_id(self) -> str:
        """
        Counterparty identifier. For cleared netting sets this returns
        the CCP id; for bilateral, the explicit counterparty id.

        Returns
        -------
        str
            Counterparty id string.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> NettingSetId.bilateral("X", "Y").counterparty_id
        'X'
        >>> NettingSetId.cleared("LCH").counterparty_id
        'LCH'
        """
        ...

    @property
    def csa_id(self) -> str | None:
        """
        CSA identifier when bilateral; ``None`` for cleared sets.

        Returns
        -------
        str or None
            CSA id string, or ``None`` for cleared netting sets.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> NettingSetId.bilateral("X", "CSA-001").csa_id
        'CSA-001'
        >>> NettingSetId.cleared("LCH").csa_id is None
        True
        """
        ...

    @property
    def ccp_id(self) -> str | None:
        """
        CCP identifier when cleared; ``None`` for bilateral sets.

        Returns
        -------
        str or None
            CCP id string, or ``None`` for bilateral netting sets.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> NettingSetId.cleared("LCH").ccp_id
        'LCH'
        >>> NettingSetId.bilateral("X", "CSA").ccp_id is None
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> NettingSetId:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical netting-set-id JSON.

        Returns
        -------
        NettingSetId
            Parsed id.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> lch = NettingSetId.cleared("LCH")
        >>> NettingSetId.from_json(lch.to_json()) == lch
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON wire form.

        Returns
        -------
        str
            JSON string accepted by ``from_json``.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(NettingSetId.cleared("LCH").to_json(), str)
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
