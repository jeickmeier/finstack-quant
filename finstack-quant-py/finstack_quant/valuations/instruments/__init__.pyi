"""
Typed instruments, builders, and JSON pricing, metric and cashflow helpers.

Mirrors ``finstack_quant_valuations::instruments``. Every typed instrument
class and its builder live directly in this module, next to the JSON helpers
(``price_instrument``, ``validate_instrument_json``, ``instrument_cashflows``).

Every typed instrument ``from_json`` accepts only the versioned
``{"schema": "finstack_quant.instrument/1", "instrument": ...}`` envelope
whose ``instrument.type`` matches the class; bare ``{"type", "spec"}``
payloads and cross-type coercion are rejected. Inputs larger than 16 MiB
raise ``ValueError`` before parsing.

Examples
--------
>>> from finstack_quant.valuations.instruments import TermLoan, list_models_grouped
>>> TermLoan.example().id
'TERM-LOAN-USD-5Y'
>>> models = list_models_grouped()["bond"]
>>> all(model in models for model in ("discounting", "hazard_rate", "tree", "rates_credit"))
True

"""

from __future__ import annotations

from finstack_quant.valuations.instruments._bond import (
    Bond as Bond,
    BondBuilder as BondBuilder,
)
from finstack_quant.valuations.instruments._term_loan import (
    OidSchedule as OidSchedule,
    TermLoan as TermLoan,
    TermLoanBuilder as TermLoanBuilder,
)
from finstack_quant.valuations.instruments._bond_quotes import (
    BondQuoteSet as BondQuoteSet,
    compute_quotes as compute_quotes,
    price_from_asw_par as price_from_asw_par,
)
from finstack_quant.valuations.instruments._bond_analytics import (
    AswSwapLegSpec as AswSwapLegSpec,
    BondYieldRisk as BondYieldRisk,
    asw_market_with_spec as asw_market_with_spec,
    asw_par_at_price_with_forward as asw_par_at_price_with_forward,
    asw_par_with_forward as asw_par_with_forward,
    asw_par_with_spec as asw_par_with_spec,
    bond_yield_risk as bond_yield_risk,
    horizon_constant_yield_value as horizon_constant_yield_value,
    moic_to_worst_with_issue_basis as moic_to_worst_with_issue_basis,
    moic_with_issue_basis as moic_with_issue_basis,
    price_from_i_spread_on_path as price_from_i_spread_on_path,
    price_from_moosmuller_ytm as price_from_moosmuller_ytm,
    resolve_settlement_date_strict as resolve_settlement_date_strict,
)
from finstack_quant.valuations.instruments._bond_breakeven import (
    BondBreakevenLadder as BondBreakevenLadder,
    BondBreakevenRow as BondBreakevenRow,
    bond_breakeven_ladder as bond_breakeven_ladder,
)
from finstack_quant.valuations.instruments._bond_workout import (
    BondWorkoutLadder as BondWorkoutLadder,
    BondWorkoutRow as BondWorkoutRow,
    bond_workout_ladder as bond_workout_ladder,
)
from finstack_quant.valuations.instruments._merton_mc import (
    BarrierCrossing as BarrierCrossing,
    MertonMcCalibrationSpec as MertonMcCalibrationSpec,
    MertonMcConfig as MertonMcConfig,
    MertonMcResult as MertonMcResult,
    PathStatistics as PathStatistics,
    PikMode as PikMode,
    PikSchedule as PikSchedule,
)
from finstack_quant.valuations.instruments._legs import (
    FixedLegSpec as FixedLegSpec,
    FloatLegSpec as FloatLegSpec,
    PremiumLegSpec as PremiumLegSpec,
    ProtectionLegSpec as ProtectionLegSpec,
)
from finstack_quant.valuations.instruments._interest_rate_future_option import (
    InterestRateFutureOption as InterestRateFutureOption,
    InterestRateFutureOptionBuilder as InterestRateFutureOptionBuilder,
)
from finstack_quant.valuations.instruments._equity_future_option import (
    EquityFutureOption as EquityFutureOption,
    EquityFutureOptionBuilder as EquityFutureOptionBuilder,
)
from finstack_quant.valuations.instruments._fx_future_option import (
    FxFutureOption as FxFutureOption,
    FxFutureOptionBuilder as FxFutureOptionBuilder,
)
from finstack_quant.valuations.instruments._volatility_index_future_option import (
    VolatilityIndexFutureOption as VolatilityIndexFutureOption,
    VolatilityIndexFutureOptionBuilder as VolatilityIndexFutureOptionBuilder,
)
from finstack_quant.valuations.instruments._interest_rate_future import (
    InterestRateFuture as InterestRateFuture,
    InterestRateFutureBuilder as InterestRateFutureBuilder,
)
from finstack_quant.valuations.instruments._equity_future import (
    EquityFuture as EquityFuture,
    EquityFutureBuilder as EquityFutureBuilder,
)
from finstack_quant.valuations.instruments._fx_future import (
    FxFuture as FxFuture,
    FxFutureBuilder as FxFutureBuilder,
)
from finstack_quant.valuations.instruments._volatility_index_future import (
    VolatilityIndexFuture as VolatilityIndexFuture,
    VolatilityIndexFutureBuilder as VolatilityIndexFutureBuilder,
)
from finstack_quant.valuations.instruments._bond_future import (
    BondFuture as BondFuture,
    BondFutureBuilder as BondFutureBuilder,
)
from finstack_quant.valuations.instruments._bond_future_basis import (
    BondFutureBasis as BondFutureBasis,
    BondFutureBasisRow as BondFutureBasisRow,
    bond_future_basis as bond_future_basis,
    delivery_invoice as delivery_invoice,
    ust_conversion_factor as ust_conversion_factor,
)
from finstack_quant.valuations.instruments._listed import (
    FutureOptionTerms as FutureOptionTerms,
    ListedFutureTerms as ListedFutureTerms,
)
from finstack_quant.valuations.instruments._inflation_bond import (
    InflationLinkedBond as InflationLinkedBond,
    InflationLinkedBondBuilder as InflationLinkedBondBuilder,
)
from finstack_quant.valuations.instruments._deposit import Deposit as Deposit, DepositBuilder as DepositBuilder
from finstack_quant.valuations.instruments._rates.cap_floor import (
    CapFloor as CapFloor,
    CapFloorBuilder as CapFloorBuilder,
)
from finstack_quant.valuations.instruments._rates.swap import (
    InterestRateSwap as InterestRateSwap,
    InterestRateSwapBuilder as InterestRateSwapBuilder,
)
from finstack_quant.valuations.instruments._rates.swaption import (
    Swaption as Swaption,
    SwaptionBuilder as SwaptionBuilder,
)
from finstack_quant.valuations.instruments._fra import (
    ForwardRateAgreement as ForwardRateAgreement,
    ForwardRateAgreementBuilder as ForwardRateAgreementBuilder,
)
from finstack_quant.valuations.instruments._credit.cds import (
    CreditDefaultSwap as CreditDefaultSwap,
    CreditDefaultSwapBuilder as CreditDefaultSwapBuilder,
)
from finstack_quant.valuations.instruments._credit.cds_option import (
    CdsOption as CdsOption,
    CdsOptionBuilder as CdsOptionBuilder,
)
from finstack_quant.valuations.instruments._credit.cds_index import (
    CdsIndex as CdsIndex,
    CdsIndexBuilder as CdsIndexBuilder,
    CdsIndexConstituent as CdsIndexConstituent,
    CdsIndexParams as CdsIndexParams,
)
from finstack_quant.valuations.instruments._credit.cds_tranche import (
    CdsTranche as CdsTranche,
    CdsTrancheBuilder as CdsTrancheBuilder,
    CdsTrancheParams as CdsTrancheParams,
    PoolLossDistribution as PoolLossDistribution,
    expected_pool_loss as expected_pool_loss,
    pool_loss_distribution as pool_loss_distribution,
)
from finstack_quant.valuations.instruments._convertible import (
    CallPutSchedule as CallPutSchedule,
    ConversionSpec as ConversionSpec,
    ConvertibleBond as ConvertibleBond,
    ConvertibleBondBuilder as ConvertibleBondBuilder,
)
from finstack_quant.valuations.instruments._convertible_spot_ladder import (
    ConvertibleSpotLadder as ConvertibleSpotLadder,
    ConvertibleSpotRow as ConvertibleSpotRow,
    convertible_spot_ladder as convertible_spot_ladder,
)
from finstack_quant.valuations.instruments._fx import (
    FxForward as FxForward,
    FxForwardBuilder as FxForwardBuilder,
    FxOption as FxOption,
    FxOptionBuilder as FxOptionBuilder,
)
from finstack_quant.valuations.instruments._repo import (
    Repo as Repo,
    RepoBuilder as RepoBuilder,
)
from finstack_quant.valuations.instruments._fx_swap import (
    FxSwap as FxSwap,
    FxSwapBuilder as FxSwapBuilder,
)
from finstack_quant.valuations.instruments._ndf import (
    Ndf as Ndf,
    NdfBuilder as NdfBuilder,
)
from finstack_quant.valuations.instruments._quanto_option import (
    QuantoOption as QuantoOption,
    QuantoOptionBuilder as QuantoOptionBuilder,
)
from finstack_quant.valuations.instruments._fx_digital_option import (
    FxDigitalOption as FxDigitalOption,
    FxDigitalOptionBuilder as FxDigitalOptionBuilder,
)
from finstack_quant.valuations.instruments._fx_touch_option import (
    FxTouchOption as FxTouchOption,
    FxTouchOptionBuilder as FxTouchOptionBuilder,
)
from finstack_quant.valuations.instruments._fx_barrier_option import (
    FxBarrierOption as FxBarrierOption,
    FxBarrierOptionBuilder as FxBarrierOptionBuilder,
)
from finstack_quant.valuations.instruments._equity_spot import (
    Equity as Equity,
    EquityBuilder as EquityBuilder,
)
from finstack_quant.valuations.instruments._fx_spot import (
    FxSpot as FxSpot,
    FxSpotBuilder as FxSpotBuilder,
)
from finstack_quant.valuations.instruments._commodity_forward import (
    CommodityForward as CommodityForward,
    CommodityForwardBuilder as CommodityForwardBuilder,
)
from finstack_quant.valuations.instruments._commodity_future import (
    CommodityFuture as CommodityFuture,
    CommodityFutureBuilder as CommodityFutureBuilder,
)
from finstack_quant.valuations.instruments._commodity_asian_option import (
    CommodityAsianOption as CommodityAsianOption,
    CommodityAsianOptionBuilder as CommodityAsianOptionBuilder,
)
from finstack_quant.valuations.instruments._commodity_spot_option import (
    CommoditySpotOption as CommoditySpotOption,
    CommoditySpotOptionBuilder as CommoditySpotOptionBuilder,
)
from finstack_quant.valuations.instruments._commodity_spread_option import (
    CommoditySpreadOption as CommoditySpreadOption,
    CommoditySpreadOptionBuilder as CommoditySpreadOptionBuilder,
)
from finstack_quant.valuations.instruments._commodity_swap import (
    CommoditySwap as CommoditySwap,
    CommoditySwapBuilder as CommoditySwapBuilder,
)
from finstack_quant.valuations.instruments._commodity_swaption import (
    CommoditySwaption as CommoditySwaption,
    CommoditySwaptionBuilder as CommoditySwaptionBuilder,
)
from finstack_quant.valuations.instruments._fx_variance_swap import (
    FxVarianceSwap as FxVarianceSwap,
    FxVarianceSwapBuilder as FxVarianceSwapBuilder,
)
from finstack_quant.valuations.instruments._variance_swap import (
    VarianceSwap as VarianceSwap,
    VarianceSwapBuilder as VarianceSwapBuilder,
)
from finstack_quant.valuations.instruments._equity_total_return_swap import (
    EquityTotalReturnSwap as EquityTotalReturnSwap,
    EquityTotalReturnSwapBuilder as EquityTotalReturnSwapBuilder,
)
from finstack_quant.valuations.instruments._equity_total_return_future import (
    EquityTotalReturnFuture as EquityTotalReturnFuture,
    EquityTotalReturnFutureBuilder as EquityTotalReturnFutureBuilder,
)
from finstack_quant.valuations.instruments._fi_index_total_return_swap import (
    FiIndexTotalReturnSwap as FiIndexTotalReturnSwap,
    FiIndexTotalReturnSwapBuilder as FiIndexTotalReturnSwapBuilder,
)
from finstack_quant.valuations.instruments._commodity_future_option import (
    CommodityFutureOption as CommodityFutureOption,
    CommodityFutureOptionBuilder as CommodityFutureOptionBuilder,
)
from finstack_quant.valuations.instruments._basis_swap import (
    BasisSwap as BasisSwap,
    BasisSwapBuilder as BasisSwapBuilder,
)
from finstack_quant.valuations.instruments._xccy_swap import (
    XccySwap as XccySwap,
    XccySwapBuilder as XccySwapBuilder,
)
from finstack_quant.valuations.instruments._cms_swap import (
    CmsSwap as CmsSwap,
    CmsSwapBuilder as CmsSwapBuilder,
)
from finstack_quant.valuations.instruments._cms_option import (
    CmsOption as CmsOption,
    CmsOptionBuilder as CmsOptionBuilder,
)
from finstack_quant.valuations.instruments._cms_spread_option import (
    CmsSpreadOption as CmsSpreadOption,
    CmsSpreadOptionBuilder as CmsSpreadOptionBuilder,
)
from finstack_quant.valuations.instruments._inflation_swap import (
    InflationSwap as InflationSwap,
    InflationSwapBuilder as InflationSwapBuilder,
)
from finstack_quant.valuations.instruments._yoy_inflation_swap import (
    YoYInflationSwap as YoYInflationSwap,
    YoYInflationSwapBuilder as YoYInflationSwapBuilder,
)
from finstack_quant.valuations.instruments._inflation_cap_floor import (
    InflationCapFloor as InflationCapFloor,
    InflationCapFloorBuilder as InflationCapFloorBuilder,
)
from finstack_quant.valuations.instruments._bermudan_swaption import (
    BermudanSwaption as BermudanSwaption,
    BermudanSwaptionBuilder as BermudanSwaptionBuilder,
)
from finstack_quant.valuations.instruments._autocallable import (
    Autocallable as Autocallable,
    AutocallableBuilder as AutocallableBuilder,
)
from finstack_quant.valuations.instruments._cliquet_option import (
    CliquetOption as CliquetOption,
    CliquetOptionBuilder as CliquetOptionBuilder,
)
from finstack_quant.valuations.instruments._private_markets_fund import (
    PrivateMarketsFund as PrivateMarketsFund,
    PrivateMarketsFundBuilder as PrivateMarketsFundBuilder,
)
from finstack_quant.valuations.instruments._asian_option import (
    AsianOption as AsianOption,
    AsianOptionBuilder as AsianOptionBuilder,
)
from finstack_quant.valuations.instruments._barrier_option import (
    BarrierOption as BarrierOption,
    BarrierOptionBuilder as BarrierOptionBuilder,
)
from finstack_quant.valuations.instruments._lookback_option import (
    LookbackOption as LookbackOption,
    LookbackOptionBuilder as LookbackOptionBuilder,
)
from finstack_quant.valuations.instruments._range_accrual import (
    RangeAccrual as RangeAccrual,
    RangeAccrualBuilder as RangeAccrualBuilder,
)
from finstack_quant.valuations.instruments._tarn import (
    Tarn as Tarn,
    TarnBuilder as TarnBuilder,
)
from finstack_quant.valuations.instruments._snowball import (
    Snowball as Snowball,
    SnowballBuilder as SnowballBuilder,
)
from finstack_quant.valuations.instruments._callable_range_accrual import (
    CallableRangeAccrual as CallableRangeAccrual,
    CallableRangeAccrualBuilder as CallableRangeAccrualBuilder,
)
from finstack_quant.valuations.instruments._agency_tba import (
    AgencyTba as AgencyTba,
    AgencyTbaBuilder as AgencyTbaBuilder,
)
from finstack_quant.valuations.instruments._agency_mbs_passthrough import (
    AgencyMbsPassthrough as AgencyMbsPassthrough,
    AgencyMbsPassthroughBuilder as AgencyMbsPassthroughBuilder,
)
from finstack_quant.valuations.instruments._dollar_roll import (
    DollarRoll as DollarRoll,
    DollarRollBuilder as DollarRollBuilder,
)
from finstack_quant.valuations.instruments._agency_cmo import (
    AgencyCmo as AgencyCmo,
    AgencyCmoBuilder as AgencyCmoBuilder,
)
from finstack_quant.valuations.instruments._basket import (
    Basket as Basket,
    BasketBuilder as BasketBuilder,
)
from finstack_quant.valuations.instruments._real_estate_asset import (
    RealEstateAsset as RealEstateAsset,
    RealEstateAssetBuilder as RealEstateAssetBuilder,
)
from finstack_quant.valuations.instruments._levered_real_estate_equity import (
    LeveredRealEstateEquity as LeveredRealEstateEquity,
    LeveredRealEstateEquityBuilder as LeveredRealEstateEquityBuilder,
)
from finstack_quant.valuations.instruments._equity import (
    EquityOption as EquityOption,
    EquityOptionBuilder as EquityOptionBuilder,
)
from finstack_quant.valuations.instruments._structured_credit.structured_credit_tranche import (
    StructuredCreditTranche as StructuredCreditTranche,
)
from finstack_quant.valuations.instruments._structured_credit.rep_line import RepLine as RepLine
from finstack_quant.valuations.instruments._structured_credit.asset_pool import AssetPool as AssetPool
from finstack_quant.valuations.instruments._structured_credit.tranche import (
    Tranche as Tranche,
    TrancheBuilder as TrancheBuilder,
)
from finstack_quant.valuations.instruments._structured_credit.tranche_structure import (
    TrancheStructure as TrancheStructure,
)
from finstack_quant.valuations.instruments._structured_credit.pool_asset import PoolAsset as PoolAsset
from finstack_quant.valuations.instruments._structured_credit.call_assumption import (
    CallAssumption as CallAssumption,
)
from finstack_quant.valuations.instruments._structured_credit.specs import (
    BalloonSpec as BalloonSpec,
    LiquidationSpec as LiquidationSpec,
    PrepaymentPenalty as PrepaymentPenalty,
    SpecialServicingSpec as SpecialServicingSpec,
)
from finstack_quant.valuations.instruments._structured_credit.borrowing_base import (
    AdvanceRate as AdvanceRate,
    BorrowingBaseRules as BorrowingBaseRules,
    ConcentrationLimit as ConcentrationLimit,
    EligibilityRule as EligibilityRule,
)
from finstack_quant.valuations.instruments._structured_credit.coverage_rules import CoverageRules as CoverageRules
from finstack_quant.valuations.instruments._structured_credit.hedge_swap import HedgeSwap as HedgeSwap
from finstack_quant.valuations.instruments._structured_credit.waterfall import Waterfall as Waterfall
from finstack_quant.valuations.instruments._structured_credit.tranche_cashflows import (
    TrancheCashflows as TrancheCashflows,
)
from finstack_quant.valuations.instruments._structured_credit.equity_metrics import EquityMetrics as EquityMetrics
from finstack_quant.valuations.instruments._structured_credit.pool_report import (
    PoolConcentrationEntry as PoolConcentrationEntry,
    PoolReport as PoolReport,
    pool_report as pool_report,
)
from finstack_quant.valuations.instruments._structured_credit.pool_stats import (
    PoolStats as PoolStats,
    calculate_pool_stats as calculate_pool_stats,
)
from finstack_quant.valuations.instruments._structured_credit.standard_deal_params import (
    StandardDealParams as StandardDealParams,
)
from finstack_quant.valuations.instruments._structured_credit.deal import (
    StructuredCredit as StructuredCredit,
    StructuredCreditBuilder as StructuredCreditBuilder,
)
from finstack_quant.valuations.instruments._metadata import (
    bond_quote_set_field_units as bond_quote_set_field_units,
    equity_metrics_field_units as equity_metrics_field_units,
    metric_metadata as metric_metadata,
    pool_report_field_units as pool_report_field_units,
    scenario_table_field_units as scenario_table_field_units,
    simulation_field_units as simulation_field_units,
    tranche_metric_field_units as tranche_metric_field_units,
    tranche_solve_field_units as tranche_solve_field_units,
)
from finstack_quant.valuations.instruments._market_history import (
    MarketScenario as MarketScenario,
    RiskFactorShift as RiskFactorShift,
    RiskFactorType as RiskFactorType,
)
from finstack_quant.valuations.instruments._pricing import (
    InstrumentCashflowEnvelope as InstrumentCashflowEnvelope,
    MarketHistory as MarketHistory,
    MetricPricingOverrides as MetricPricingOverrides,
    PriceExtras as PriceExtras,
    RiskLadder as RiskLadder,
    instrument_cashflows as instrument_cashflows,
    list_models as list_models,
    list_models_grouped as list_models_grouped,
    list_standard_metrics as list_standard_metrics,
    list_standard_metrics_grouped as list_standard_metrics_grouped,
    metrics_for_instrument as metrics_for_instrument,
    price_driver_fields as price_driver_fields,
    price_instrument as price_instrument,
    risk_ladder as risk_ladder,
    standard_deal_families as standard_deal_families,
    standard_option_greeks as standard_option_greeks,
)
from finstack_quant.valuations.instruments._asset_backed_facility.facility_terms import (
    AmortizationEvent as AmortizationEvent,
    TermOutSpec as TermOutSpec,
)
from finstack_quant.valuations.instruments._asset_backed_facility.facility import (
    AssetBackedFacility as AssetBackedFacility,
    AssetBackedFacilityBuilder as AssetBackedFacilityBuilder,
    FacilityProjection as FacilityProjection,
)
from finstack_quant.valuations.instruments._revolving_credit.facility import (
    RevolvingCredit as RevolvingCredit,
    RevolvingCreditBuilder as RevolvingCreditBuilder,
)
from finstack_quant.valuations.instruments._structured_credit.stochastic_result import (
    StochasticPricingResult as StochasticPricingResult,
)
from finstack_quant.valuations.instruments._structured_credit.simulation_run import SimulationRun as SimulationRun
from finstack_quant.valuations.instruments._structured_credit.diagnostics import (
    SimulationDiagnostics as SimulationDiagnostics,
)
from finstack_quant.valuations.instruments._structured_credit.tranche_analytics import (
    OasResult as OasResult,
    ScenarioTable as ScenarioTable,
    TrancheMetrics as TrancheMetrics,
    calculate_yield_risk as calculate_yield_risk,
    tranche_breakeven_cdr as tranche_breakeven_cdr,
    tranche_discount_margin as tranche_discount_margin,
    tranche_metrics as tranche_metrics,
    tranche_oas as tranche_oas,
    tranche_scenario_table as tranche_scenario_table,
)

from finstack_quant.valuations.instruments._json_validation import (
    validate_instrument_json as validate_instrument_json,
    instrument_envelope_from_spec as instrument_envelope_from_spec,
)

__all__ = [
    "AdvanceRate",
    "AmortizationEvent",
    "AssetBackedFacility",
    "AssetBackedFacilityBuilder",
    "AswSwapLegSpec",
    "BalloonSpec",
    "BondYieldRisk",
    "BorrowingBaseRules",
    "ConcentrationLimit",
    "Deposit",
    "DepositBuilder",
    "InflationLinkedBond",
    "InflationLinkedBondBuilder",
    "BondFuture",
    "InterestRateFutureOption",
    "InterestRateFutureOptionBuilder",
    "EquityFutureOption",
    "EquityFutureOptionBuilder",
    "FxFutureOption",
    "FxFutureOptionBuilder",
    "PoolLossDistribution",
    "RiskFactorShift",
    "RiskFactorType",
    "VolatilityIndexFutureOption",
    "VolatilityIndexFutureOptionBuilder",
    "FutureOptionTerms",
    "BondFutureBuilder",
    "InterestRateFuture",
    "InterestRateFutureBuilder",
    "EquityFuture",
    "EquityFutureBuilder",
    "FxFuture",
    "FxFutureBuilder",
    "VolatilityIndexFuture",
    "VolatilityIndexFutureBuilder",
    "ListedFutureTerms",
    "EligibilityRule",
    "FacilityProjection",
    "LiquidationSpec",
    "PrepaymentPenalty",
    "RevolvingCredit",
    "RevolvingCreditBuilder",
    "SimulationDiagnostics",
    "SpecialServicingSpec",
    "StochasticPricingResult",
    "TermOutSpec",
    "AssetPool",
    "BarrierCrossing",
    "Bond",
    "BondBuilder",
    "BondQuoteSet",
    "BondBreakevenLadder",
    "BondBreakevenRow",
    "BondWorkoutLadder",
    "BondWorkoutRow",
    "BondFutureBasis",
    "BondFutureBasisRow",
    "CallAssumption",
    "CallPutSchedule",
    "CapFloor",
    "CapFloorBuilder",
    "CdsIndex",
    "CdsIndexBuilder",
    "CdsIndexConstituent",
    "CdsIndexParams",
    "CdsOption",
    "CdsOptionBuilder",
    "CdsTranche",
    "CdsTrancheBuilder",
    "CdsTrancheParams",
    "ConversionSpec",
    "ConvertibleBond",
    "ConvertibleBondBuilder",
    "ConvertibleSpotLadder",
    "ConvertibleSpotRow",
    "CoverageRules",
    "CreditDefaultSwap",
    "CreditDefaultSwapBuilder",
    "EquityMetrics",
    "Equity",
    "EquityBuilder",
    "EquityOption",
    "Autocallable",
    "AutocallableBuilder",
    "CliquetOption",
    "CliquetOptionBuilder",
    "PrivateMarketsFund",
    "PrivateMarketsFundBuilder",
    "AsianOption",
    "AsianOptionBuilder",
    "BarrierOption",
    "BarrierOptionBuilder",
    "LookbackOption",
    "LookbackOptionBuilder",
    "RangeAccrual",
    "RangeAccrualBuilder",
    "Tarn",
    "TarnBuilder",
    "Snowball",
    "SnowballBuilder",
    "CallableRangeAccrual",
    "CallableRangeAccrualBuilder",
    "AgencyTba",
    "AgencyTbaBuilder",
    "AgencyMbsPassthrough",
    "AgencyMbsPassthroughBuilder",
    "DollarRoll",
    "DollarRollBuilder",
    "AgencyCmo",
    "AgencyCmoBuilder",
    "Basket",
    "BasketBuilder",
    "RealEstateAsset",
    "RealEstateAssetBuilder",
    "LeveredRealEstateEquity",
    "LeveredRealEstateEquityBuilder",
    "BasisSwap",
    "BasisSwapBuilder",
    "XccySwap",
    "XccySwapBuilder",
    "CmsSwap",
    "CmsSwapBuilder",
    "CmsOption",
    "CmsOptionBuilder",
    "CmsSpreadOption",
    "CmsSpreadOptionBuilder",
    "InflationSwap",
    "InflationSwapBuilder",
    "YoYInflationSwap",
    "YoYInflationSwapBuilder",
    "InflationCapFloor",
    "InflationCapFloorBuilder",
    "BermudanSwaption",
    "BermudanSwaptionBuilder",
    "CommodityFutureOption",
    "CommodityFutureOptionBuilder",
    "FxSpot",
    "FxSpotBuilder",
    "CommodityForward",
    "CommodityForwardBuilder",
    "CommodityFuture",
    "CommodityFutureBuilder",
    "CommodityAsianOption",
    "CommodityAsianOptionBuilder",
    "CommoditySpotOption",
    "CommoditySpotOptionBuilder",
    "CommoditySpreadOption",
    "CommoditySpreadOptionBuilder",
    "CommoditySwap",
    "CommoditySwapBuilder",
    "CommoditySwaption",
    "CommoditySwaptionBuilder",
    "FxVarianceSwap",
    "FxVarianceSwapBuilder",
    "VarianceSwap",
    "VarianceSwapBuilder",
    "EquityTotalReturnSwap",
    "EquityTotalReturnSwapBuilder",
    "EquityTotalReturnFuture",
    "EquityTotalReturnFutureBuilder",
    "FiIndexTotalReturnSwap",
    "FiIndexTotalReturnSwapBuilder",
    "Repo",
    "RepoBuilder",
    "FxSwap",
    "FxSwapBuilder",
    "Ndf",
    "NdfBuilder",
    "QuantoOption",
    "QuantoOptionBuilder",
    "FxDigitalOption",
    "FxDigitalOptionBuilder",
    "FxTouchOption",
    "FxTouchOptionBuilder",
    "FxBarrierOption",
    "FxBarrierOptionBuilder",
    "EquityOptionBuilder",
    "FixedLegSpec",
    "FloatLegSpec",
    "ForwardRateAgreement",
    "ForwardRateAgreementBuilder",
    "FxForward",
    "FxForwardBuilder",
    "FxOption",
    "FxOptionBuilder",
    "HedgeSwap",
    "InstrumentCashflowEnvelope",
    "InterestRateSwap",
    "InterestRateSwapBuilder",
    "MarketHistory",
    "MarketScenario",
    "MertonMcCalibrationSpec",
    "MertonMcConfig",
    "MertonMcResult",
    "MetricPricingOverrides",
    "OasResult",
    "PathStatistics",
    "PikMode",
    "PikSchedule",
    "PoolAsset",
    "PoolConcentrationEntry",
    "PoolReport",
    "PoolStats",
    "PremiumLegSpec",
    "PriceExtras",
    "RiskLadder",
    "ProtectionLegSpec",
    "RepLine",
    "ScenarioTable",
    "SimulationRun",
    "StandardDealParams",
    "StructuredCredit",
    "StructuredCreditTranche",
    "StructuredCreditBuilder",
    "Swaption",
    "SwaptionBuilder",
    "OidSchedule",
    "TermLoan",
    "TermLoanBuilder",
    "Tranche",
    "TrancheBuilder",
    "TrancheCashflows",
    "TrancheMetrics",
    "TrancheStructure",
    "Waterfall",
    "bond_quote_set_field_units",
    "bond_breakeven_ladder",
    "bond_workout_ladder",
    "bond_future_basis",
    "calculate_pool_stats",
    "calculate_yield_risk",
    "compute_quotes",
    "convertible_spot_ladder",
    "delivery_invoice",
    "price_from_asw_par",
    "asw_market_with_spec",
    "asw_par_at_price_with_forward",
    "asw_par_with_forward",
    "asw_par_with_spec",
    "bond_yield_risk",
    "horizon_constant_yield_value",
    "moic_to_worst_with_issue_basis",
    "moic_with_issue_basis",
    "price_from_i_spread_on_path",
    "price_from_moosmuller_ytm",
    "resolve_settlement_date_strict",
    "instrument_cashflows",
    "instrument_envelope_from_spec",
    "list_models",
    "list_models_grouped",
    "list_standard_metrics",
    "list_standard_metrics_grouped",
    "metric_metadata",
    "metrics_for_instrument",
    "pool_loss_distribution",
    "pool_report",
    "pool_report_field_units",
    "standard_deal_families",
    "standard_option_greeks",
    "scenario_table_field_units",
    "simulation_field_units",
    "equity_metrics_field_units",
    "expected_pool_loss",
    "price_driver_fields",
    "price_instrument",
    "risk_ladder",
    "tranche_breakeven_cdr",
    "tranche_discount_margin",
    "tranche_metric_field_units",
    "tranche_metrics",
    "tranche_oas",
    "tranche_scenario_table",
    "tranche_solve_field_units",
    "ust_conversion_factor",
    "validate_instrument_json",
]
