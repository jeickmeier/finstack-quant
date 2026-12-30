"""Track trade, production and physical flows across regions.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("regional_spec.schema.json"))["examples"][0]
>>> econ.regional(spec)["regions"]
['A', 'B']
"""

from __future__ import annotations
from finstack_quant._wire.econ import (
    FootprintFit,
    FootprintSpec,
    IncidenceFit,
    IncidenceSpec,
    IoCatalogueFit,
    IoCatalogueSpec,
    IoInspection,
    IoReadFit,
    IoReadSpec,
    NetworkFit,
    NetworkSpec,
    RegionalFit,
    RegionalSpec,
    SparseIoFit,
    SparseIoSpec,
    ValueChainFit,
    ValueChainSpec,
)

def footprint(spec: FootprintSpec) -> FootprintFit:
    """Trace physical flows from producing sectors to final users across regions.

    Parameters
    ----------
    spec : FootprintSpec
        Supply a balanced regional table in a single monetary unit and one or more named
        satellites. Each carries a physical unit, signed production by sector and direct
        flows by final-use column. Use the original sector and use order before
        aggregation. Inactive sectors require zero production flows.
        An optional monetary demand_shock uses the supplier-by-use shape and keeps direct
        flows fixed. Optional region_map and industry_map combine labels before estimation.
        For a later table and matching satellites in current, factors default to intensity,
        technology and final_demand. Replace final_demand with level, mix and destination
        when every use has positive spending.

    Returns
    -------
    FootprintFit
        The aggregated table, region and industry labels, and accounts in satellite order.
        Each account contains physical flows per monetary unit, embodied flows by supplier
        and use, territorial and consumption totals in the indicator's unit, and optional
        shock impacts and two-period contributions. Zero expenditure leaves the direct
        intensity undefined (None).

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Units, periods, labels or shapes disagree, or a shock implies negative final use.
    RuntimeError
        The production system cannot be solved or flow contributions fail to reconcile.

    Sources
    -------
    - Stadler (2021). Pymrio – A Python Based Multi-Regional Input-Output Analysis Toolbox.
      https://doi.org/10.5334/jors.251
    - Pymrio. account equations.
      https://pymrio.readthedocs.io/en/latest/math.html
    - Dietzenbacher and Los (1998). Structural Decomposition Techniques: Sense and Sensitivity.
      https://doi.org/10.1080/09535319800000023

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("footprint_spec.schema.json"))["examples"][0]
    >>> emissions = econ.footprint(spec)["accounts"][0]
    >>> emissions["unit"]
    't CO2'
    >>> import numpy as np
    >>> np.testing.assert_allclose(emissions["impact"], 1.4, atol=1e-12, rtol=0)
    """
    ...

def incidence(spec: IncidenceSpec) -> IncidenceFit:
    """Measure shock incidence and compare first- and second-order GDP changes with exact equilibria.

    Parameters
    ----------
    spec : IncidenceSpec
        Supply network as a network_equilibrium specification. Its natural log productivity,
        endowment and markup changes define one direction. Supply a nonempty list of
        finite scales multiplying that direction. Zero recovers the benchmark and
        negative scales reverse every shock. The central check requires a positive
        step whose square is finite and at least double-precision machine epsilon. Central checks
        use a clearing tolerance of at most 1e-13. Small steps amplify roundoff in
        the curvature estimate. Set full to True for all shock coordinates or False
        for directional results alone.

    Returns
    -------
    IncidenceFit
        Revenue and cost Domar weights, directional log price and wage changes, technology,
        factor supply and allocation effects, and log real GDP changes in scale order.
        The adjustments list records negative benchmark flows replaced at calibration.
        Output levels use benchmark monetary units. The output gap is log efficient output
        less log observed output. The Harberger approximation uses efficient-point curvature.
        With full enabled the gradient, analytic and central Hessians and price and wage
        Jacobians order inputs by sector productivity, factor endowments and sector
        markups. Otherwise these arrays are None.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The benchmark, scales or step violate the model constraints, or the request exceeds
        a work or memory limit.
    RuntimeError
        Market clearing, differentiation or an independent equilibrium check fails.

    Sources
    -------
    - Baqaee and Farhi (2017). The Macroeconomic Impact of Microeconomic Shocks: Beyond Hulten’s
      Theorem.
      https://www.nber.org/papers/w23145
    - Baqaee and Farhi (2017). Productivity and Misallocation in General Equilibrium.
      https://www.nber.org/papers/w24007

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("incidence_spec.schema.json"))["examples"][0]
    >>> fit = econ.incidence(spec)
    >>> fit["full_hessian"] is None
    True
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["output_gap"], 0.0, atol=1e-11, rtol=0)
    """
    ...

def inspect_io(spec: IoReadSpec) -> IoInspection:
    """Inspect signed flows and conflicting output margins before repairing a source table.

    Parameters
    ----------
    spec : IoReadSpec
        Supply up to 128 MiB of original file bytes as integers from 0 to 255, an
        optional 64-digit hexadecimal sha256, metadata with source, valuation, year
        and units, and format csv, tsv, text, xls or xlsx. Use member for an exact
        ZIP path and sheet for a workbook selector with kind "name" or "index"
        and value giving the exact sheet name or zero-based index.
        For generic layout supply sectors in supplier and
        purchaser order followed by final-use columns labelled by uses. Non-numeric
        cells are rejected unless zero_non_numeric is enabled for a generic workbook.
        Omit sectors and uses for provider layouts. Use "wiod2013" or an oecd_icio
        object with release 2016, 2018, 2021 or 2023 and merge_subdivisions=False
        to preserve the original OECD production axes.

    Returns
    -------
    IoInspection
        Regional table with signed entries in source units, original digest, layout,
        member and sheet names when present, and cell replacements. table.output uses
        the reported sales column, then the reported purchases row, then total sales.
        purchase_output holds the separate bottom row or None. Value added is reported
        or derived without clipping. sales_rounding subtracts sales from table.output.
        purchase_rounding subtracts purchases and primary inputs from purchase_output
        when present, otherwise from table.output. Use read_io for validated accounts.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The source, digest, selectors, year, labels, dimensions or numeric fields are
        invalid, decoding exceeds resource limits or subdivision merging is requested.
    RuntimeError
        A derived account or rounding residual cannot be represented.

    Sources
    -------
    - United Nations (2018). Handbook on Supply, Use and Input-Output Tables with Extensions and
      Applications.
      https://unstats.un.org/unsd/nationalaccount/capdev/resources/details?resourceid=36&resourcetype=handbook

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("io_read_spec.schema.json"))["examples"][0]
    >>> econ.inspect_io(spec)["purchase_output"] is None
    True
    """
    ...

def io_catalogue(spec: IoCatalogueSpec) -> IoCatalogueFit:
    """Filter official input-output releases and verify supplied files by SHA-256.

    Parameters
    ----------
    spec : IoCatalogueSpec
        Optional provider, release string and calendar year restrict the catalogue.
        Use oecd_icio, wiod, exiobase_pxp, exiobase_ixi or gloria. Specify all three
        filters to verify files. Each file requires a plain filename, bytes as integers
        from 0 to 255, lowercase hexadecimal sha256, source and licence. Pass previous
        manifest entries in cache. Set replace to True to accept changed content or
        provenance for the same provider, release, year and filename. To list releases,
        pass empty lists for files and cache and set replace to False. The catalogue
        performs no downloads or file writes.

    Returns
    -------
    IoCatalogueFit
        Matching releases with year ranges and source URLs, active manifest entries
        including byte counts and digests, and names of files reused from the cache.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The selection, metadata, file name or digest is invalid, or replacement conflicts
        with the supplied cache.

    Sources
    -------
    - Yamano, Alsamawi, Webb, Cimper, Zürcher and Chiapin Pechansky (2023). Development of the
      OECD Inter Country Input-Output Database 2023.
      https://doi.org/10.1787/5a5d0665-en

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("io_catalogue_spec.schema.json"))["examples"][0]
    >>> econ.io_catalogue(spec)["releases"][0]["provider"]
    'oecd_icio'
    """
    ...

def network_equilibrium(spec: NetworkSpec) -> NetworkFit:
    """Solve a production network with constant elasticities of substitution and endogenous wages.

    Parameters
    ----------
    spec : NetworkSpec
        Supply a balanced table with positive output in each sector and positive total
        final expenditure. Omit linear shocks, extraction and household_consumption.
        Sector elasticity and household_elasticity are nonnegative and default to one. Supply
        intermediate_elasticity by sector to nest intermediate inputs separately.
        Benchmark markups are gross ratios of at least one, defaulting to one. Omit factors
        for one shared factor. Otherwise supply categories with names and common shares
        summing to one or payments with names and an industry-by-factor values
        matrix in table units excluding profits. The productivity
        and markup_shocks by sector and endowments by factor are natural log changes,
        zero if absent. Choose newton (default) or fixed_point for solver. The log
        tolerance lies in (0, 1e-4] and defaults to 1e-10. Each loop allows max_iterations
        steps, a positive count defaulting to 200. Set adjust_negative to True to replace
        negative transactions and final sales with zero before balance checks. The
        default rejects them.

    Returns
    -------
    NetworkFit
        Sector prices and factor wages relative to the unit benchmark, quantities in base
        prices, and sales, profits and factor payments in monetary units. Nominal GDP
        stays at initial final expenditure. Cost shares order suppliers before factors.
        The result includes real GDP, the deflator, market residuals, accepted iteration
        history and an audit of negative-flow replacements.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The table, shares, elasticities, shocks or iteration settings are invalid.
    RuntimeError
        Price or wage iteration fails to clear markets or produces a nonfinite result.

    Sources
    -------
    - Baqaee and Farhi (2017). Productivity and Misallocation in General Equilibrium.
      https://www.nber.org/papers/w24007

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("network_spec.schema.json"))["examples"][0]
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.network_equilibrium(spec)["real_gdp"], 110.0, atol=1e-9, rtol=0)
    """
    ...

def read_io(spec: IoReadSpec) -> IoReadFit:
    """Read regional input-output flows from a supplied file and check its provenance.

    Parameters
    ----------
    spec : IoReadSpec
        Supply the complete file bytes as integers from 0 to 255, up to 128 MiB.
        Optional sha256 checks the original bytes against a 64-digit hexadecimal digest.
        Choose csv, tsv, text (whitespace), xls or xlsx for format. Text uses UTF-8.
        Archive members and internal XLSX parts share a 256 MiB expansion budget. Set member for an
        exact ZIP path, including for a wrapped XLSX. Multiple worksheets require sheet
        with kind name or index and value set to the exact name or zero-based position.
        Supply metadata with year, source, units and valuation. For generic layout,
        provide a headerless matrix with supplier rows, purchaser columns in sectors
        order and final demand columns in uses order. Set zero_non_numeric to True
        only for generic worksheets to record and replace nonnumeric cells with zero.
        The default rejects them. For provider labels omit both axes and use wiod2013
        or an oecd_icio object with release 2016, 2018, 2021 or 2023 and a boolean
        merge_subdivisions for China and Mexico.

    Returns
    -------
    IoReadFit
        The regional table and national input-output specification in the supplied
        monetary units, the original SHA-256 digest, layout and per-sector residuals.
        sales_rounding is output less intermediate and final sales. purchase_rounding
        is output less intermediate purchases and primary inputs.
        Unused ZIP member and worksheet names are None. Replacements report one-based
        row and column numbers and the original cell text.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The digest, selection, labels, dimensions, numeric fields or file format are
        invalid, the source exceeds decoding limits or the accounts are inconsistent.
    RuntimeError
        A total or rounding residual cannot be represented.

    Sources
    -------
    - Yamano, Alsamawi, Webb, Cimper, Zürcher and Chiapin Pechansky (2023). Development of the
      OECD Inter Country Input-Output Database 2023.
      https://doi.org/10.1787/5a5d0665-en

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("io_read_spec.schema.json"))["examples"][0]
    >>> "table" in econ.read_io(spec)
    True
    """
    ...

def regional(spec: RegionalSpec) -> RegionalFit:
    """Aggregate regional production accounts and measure bilateral trade.

    Parameters
    ----------
    spec : RegionalSpec
        Supply a balanced table with region-industry sectors and destination-category uses.
        Transactions have suppliers in rows and purchasers in columns. Demand uses the
        same rows and a column per final use. Include metadata for source, year, units
        and valuation. Omit output and value_added to derive them. Optional region_map
        and industry_map rename or combine labels once on the relevant axes, leaving
        unmapped labels unchanged. Optional extraction targets distinct aggregated regions
        with positive output. Choose backward, forward or partial with a share in (0, 1],
        or complete with a share of one.

    Returns
    -------
    RegionalFit
        The mapped table and global accounts, including any extraction losses. Blocks
        include domestic pairs in source-major order. Trade matrices use origin rows and
        destination columns with zero diagonal. Exports and imports use the table's monetary
        unit and follow the first appearance of each producing region.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Accounts do not balance or a label, map, extraction or table dimension is invalid.
    RuntimeError
        Aggregation overflows or the global input-output solve fails.

    Sources
    -------
    - Miller and Blair (2022). Input–Output Analysis: Foundations and Extensions.
      https://doi.org/10.1017/9781108676212

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("regional_spec.schema.json"))["examples"][0]
    >>> econ.regional(spec)["trade"]
    [[0.0, 10.0], [30.0, 0.0]]
    """
    ...

def sparse_io(spec: SparseIoSpec) -> SparseIoFit:
    """Solve selected demand or price responses from sparse technical coefficients.

    Parameters
    ----------
    spec : SparseIoSpec
        Supply unique sector labels and distinct coefficients with zero-based supplier and
        purchaser indices and positive input per unit of purchaser output. Omitted entries
        are zero. Set transpose to False for unit-demand shocks or True for the price dual.
        Request one or more distinct zero-based columns or omit for all. Set block_size
        from 1 through 4,294,967,295 to bound simultaneous solves. Optional groups
        provide one nonblank label per sector, trimmed before grouping, and default
        to a single group named total. Set aggregate_only to omit sector values.

    Returns
    -------
    SparseIoFit
        Unit responses by requested column then sector, empty in aggregate-only mode,
        and totals by requested column then group in first appearance order. Residuals
        follow groups for dual aggregation and requested columns otherwise. Diagnostics
        include factor fill, block size and estimated storage and workspace in bytes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Indices, labels, coefficients or settings are invalid, the system is unproductive,
        elimination is ill-conditioned or the requested work exceeds a resource limit.
    RuntimeError
        The response is nonfinite or fails the residual check.

    Sources
    -------
    - Berman and Plemmons (1994). Nonnegative Matrices in the Mathematical Sciences.
      https://doi.org/10.1137/1.9781611971262

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("sparse_io_spec.schema.json"))["examples"][0]
    >>> fit = econ.sparse_io(spec)
    >>> fit["columns"]
    [0]
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["totals"][0], [1.5384615384615385], atol=1e-12, rtol=0)
    """
    ...

def value_chain(spec: ValueChainSpec) -> ValueChainFit:
    """Decompose an exporting region's gross sales abroad by value origin and final absorption.

    Parameters
    ----------
    spec : ValueChainSpec
        Supply a balanced regional table with supplier rows, intermediate purchaser
        columns and final demand by destination and use. All flows share a monetary unit
        and valuation basis. Set exporter to the exact region label of a producer, even
        if the region sells only domestically.

    Returns
    -------
    ValueChainFit
        Gross exports, domestic and foreign content, returned domestic value, pure double
        counting and the nine Koopman–Wang–Wei terms in equation (36) order. Sector rows
        follow table order and amounts retain table units. The backward and forward
        specialization shares, domestic share, participation and value-added export ratio
        are decimal fractions or None for zero exports. Participation may exceed one.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The region is unknown or the table has invalid labels, units, dimensions or flows.
    RuntimeError
        A domestic or global solve fails or the export decomposition cannot be reconciled.

    Sources
    -------
    - Koopman, Wang and Wei (2012). Tracing Value-Added and Double Counting in Gross Exports.
      https://www.nber.org/papers/w18579

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("value_chain_spec.schema.json"))["examples"][0]
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.value_chain(spec)["vs_share"], 0.4, atol=1e-12, rtol=0)
    """
    ...
