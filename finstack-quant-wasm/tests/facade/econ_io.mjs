// Synthetic A/B table and independent controls from the Stage 11 study.
// The file fixtures are authored offline in econ/tests/reference/io_reader.py.
import { rejects, verify } from './econ_empirical.mjs';

const metadata = {
  region: 'World',
  year: 2020,
  unit: 'USD',
  valuation: 'basic',
  source: 'control',
  final_demand_label: 'consumption',
  primary_input_label: 'value added',
};
const axes = {
  layout: 'generic',
  metadata,
  sectors: [
    { region: 'A', industry: 's' },
    { region: 'B', industry: 's' },
  ],
  uses: [
    { region: 'A', category: 'f' },
    { region: 'B', category: 'f' },
  ],
};
const csv = {
  ...axes,
  format: 'csv',
  bytes: Array.from(new TextEncoder().encode('20,5,70,5\n20,0,10,20\n')),
  sha256: 'ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25',
};
const files = {
  zip: {
    format: 'csv',
    member: '2020.csv',
    sha256: '394d9294a648c0dbc7ad12b7633ba2f8788e7e62663a968e7fd38309c164591d',
  },
  xlsx: {
    format: 'xlsx',
    sheet: { kind: 'name', value: 'Data' },
    sha256: '6fe840d72561e825384b7232d5d4d93cc605705eb34addea08870b07ec9844d9',
  },
  xls: {
    format: 'xls',
    sheet: { kind: 'index', value: 1 },
    sha256: '44538fa5d21b23eb62fa142f1783b7511649841d4514988ffde35b1c6c1aea46',
  },
};
const satellites = [{ name: 'emissions', unit: 't CO2', production: [10, 10], direct: [1, 1] }];

function study(econ, source) {
  const read = econ.readIo(source);
  verify(
    read,
    {
      sha256: source.sha256,
      member: source.member ?? null,
      sheet: source.sheet ? 'Data' : null,
      replacements: [],
      sales_rounding: [0, 0],
      purchase_rounding: [0, 0],
      table: {
        transactions: [
          [20, 5],
          [20, 0],
        ],
        demand: [
          [70, 5],
          [10, 20],
        ],
        output: [100, 50],
        value_added: [60, 45],
      },
      national: {
        sectors: ['A/s', 'B/s'],
        final_demand: [75, 30],
        named_demand_shock: null,
        fixed_output_change: null,
      },
    },
    'readIo'
  );
  const { table, national } = read;
  verify(
    econ.leontief({ ...national, named_demand_shock: { 'A/s': 7.8 }, cost_shock: [0.078, 0] }),
    {
      output_change: [10, 2],
      leontief_price_change: [0.1, 0.01],
      ghosh_price_change: [0.1, 0.04],
      network: { domar_weights: [0.9523809523809523, 0.47619047619047616] },
    },
    'leontief'
  );
  verify(
    econ.regional({ table }),
    {
      regions: ['A', 'B'],
      intermediate_trade: [
        [0, 5],
        [20, 0],
      ],
      final_trade: [
        [0, 5],
        [10, 0],
      ],
      trade: [
        [0, 10],
        [30, 0],
      ],
      exports: [10, 30],
      imports: [30, 10],
    },
    'regional'
  );
  verify(
    econ.footprint({
      table,
      satellites,
      demand_shock: [
        [7.8, 0],
        [0, 0],
      ],
    }),
    {
      accounts: [
        {
          intensities: [0.1, 0.2],
          multipliers: [0.1794871794871795, 0.21794871794871795],
          territorial: [11, 11],
          production_total: 20,
          direct_total: 2,
          consumption_total: 22,
          impact: 1.4,
        },
      ],
    },
    'footprint'
  );
  // A alone gains 10% productivity. Match the absolute tolerances in 2026-12-29-production.md.
  const aOnly = { table: national, productivity: [0.09531017980432493, 0] };
  const prices = econ.networkEquilibrium(aOnly);
  const effect = econ.incidence({ network: aOnly, scales: [0, 1], full: false, step: 0.001 });
  for (const [label, actual, expected, tolerance] of [
    ['real GDP', prices.real_gdp, 114.97698178886147, 1e-8],
    ['price A', prices.prices[0], 0.8849779600251736, 1e-10],
    ['price B', prices.prices[1], 0.9878550981110708, 1e-10],
    ['exact growth', effect.exact, 0.09077159981364279, 1e-10],
    ['linear growth', effect.linear, 0.09077159981364279, 1e-10],
    ['output gap', effect.output_gap, 0, 1e-10],
  ]) {
    if (!(Math.abs(actual - expected) < tolerance)) {
      throw new Error(`A-only shock ${label} expected ${expected}, got ${actual}`);
    }
  }
  // Cobb–Douglas log productivity shocks equal each primary-input share
  // times log(1.1). At the benchmark wage both unit prices become 10/11.
  const network = { table: national, productivity: [0.05718610788259496, 0.08577916182389243] };
  verify(
    econ.networkEquilibrium(network),
    {
      prices: [0.9090909090909091, 0.9090909090909091],
      quantities: [110, 55],
      nominal_gdp: 105,
      real_gdp: 115.5,
    },
    'networkEquilibrium'
  );
  verify(
    econ.incidence({ network, scales: [0, 1], full: false, step: 0.001 }),
    {
      revenue_domar: [0.9523809523809523, 0.47619047619047616],
      cost_domar: [0.9523809523809523, 0.47619047619047616],
      exact: 0.09531017980432493,
      output_gap: 0,
      full_hessian: null,
    },
    'incidence'
  );
  return table;
}

export async function checkIoFiles(econ, load) {
  for (const [extension, source] of Object.entries(files)) {
    const url = new URL(
      `../../../finstack-quant/econ/tests/data/io_reader.${extension}`,
      import.meta.url
    );
    const bytes = Array.from(await load(url));
    const request = { ...axes, ...source, bytes };
    study(econ, request);
    if (extension === 'zip') {
      rejects('validation', () => econ.readIo({ ...request, member: '../2020.csv' }));
    } else {
      rejects('validation', () =>
        econ.readIo({ ...request, sheet: { kind: 'name', value: 'Absent' } })
      );
    }
    if (extension === 'xlsx') {
      const notes = {
        ...source,
        bytes,
        metadata,
        layout: 'generic',
        sheet: { kind: 'name', value: 'Notes' },
        sectors: [{ region: 'A', industry: 's' }],
        uses: [{ region: 'A', category: 'f' }],
      };
      rejects('validation', () => econ.readIo(notes));
      verify(
        econ.readIo({ ...notes, zero_non_numeric: true }),
        {
          sheet: 'Notes',
          replacements: [{ row: 4, column: 3, original: 'missing' }],
          table: { transactions: [[0]], demand: [[2]], output: [2], value_added: [2] },
        },
        'worksheet substitution'
      );
    }
  }
}

export const ioCases = {
  'signed source inspection keeps negative value added before repair'(econ) {
    const bytes = Array.from(new TextEncoder().encode('-2,5,0,0\n6,0,0,0\n'));
    const request = { ...axes, bytes, format: 'csv' };
    const inspection = econ.inspectIo(request);
    verify(
      inspection,
      {
        table: {
          transactions: [
            [-2, 5],
            [6, 0],
          ],
          output: [3, 6],
          value_added: [-1, 1],
        },
        purchase_output: null,
      },
      'signed inspection'
    );
    verify(Object.hasOwn(inspection, 'national'), false, 'inspection omits national accounts');
    verify(
      econ.schema.validate('io_inspection.schema.json', inspection).has_errors,
      false,
      'inspection schema'
    );
    rejects('validation', () => econ.readIo(request));
    rejects('validation', () => econ.inspectIo({ ...request, sha256: csv.sha256 }));
    rejects('validation', () =>
      econ.inspectIo({
        ...request,
        bytes: Array.from(new TextEncoder().encode('NaN,5,0,0\n6,0,0,0\n')),
      })
    );
  },
  'both published output margins are visible before fixed account repair'(econ) {
    const request = {
      bytes: Array.from(
        new TextEncoder().encode(`,CAN_A,USA_B,CAN_HFCE,USA_HFCE,OUT
CAN_A,1,1,7,0,10
USA_B,1,1,0,13,20
VALU,6,14,0,0,20
OUT,11,19,7,13,30
`)
      ),
      format: 'csv',
      layout: { oecd_icio: { release: 2023, merge_subdivisions: false } },
      metadata,
    };
    const report = econ.inspectIo(request);
    verify(
      report,
      {
        table: { output: [10, 20] },
        purchase_output: [11, 19],
        sales_rounding: [1, 5],
        purchase_rounding: [3, 3],
      },
      'disagreeing OECD margins'
    );
    rejects('validation', () => econ.readIo(request));
    rejects('validation', () =>
      econ.inspectIo({ ...request, metadata: { ...metadata, year: 2022 } })
    );
    rejects('validation', () =>
      econ.inspectIo({
        ...request,
        layout: { oecd_icio: { release: 2023, merge_subdivisions: true } },
      })
    );
    // The sales margin and supplied primary inputs specify the Stage 11.2 RAS example.
    const { table } = econ.balance({
      sectors: ['CAN/A', 'USA/B'],
      transactions: report.table.transactions,
      accounts: { output: [10, 20], final_demand: [7, 13], value_added: [6, 14] },
    });
    verify(
      table,
      {
        transactions: [
          [1.2, 1.8],
          [2.8, 4.2],
        ],
        named_demand_shock: null,
        fixed_output_change: null,
      },
      'balanced accounts'
    );
    verify(econ.leontief(table).output, [10, 20], 'repaired output');
  },
  'synthetic provider layouts and delimited tables'(econ) {
    // Explicit input rows and checks from econ/tests/macro_econ/providers.rs.
    const encoder = new TextEncoder();
    const icio = Array.from(
      encoder.encode(`,CN1_A,CN2_A,MX1_B,MX2_B,CN1_HFCE,CN2_HFCE,MX1_HFCE,MX2_HFCE,OUT
MX1_B,5,5,0,0,2,3,5,5,25
CN1_A,5,5,2,1,20,20,2,1,56
MX2_B,5,5,0,0,2,3,5,5,25
CN2_A,5,5,1,1,15,15,1,1,44
VALU,36,24,22,23,0,0,0,0,105
OUT,56,44,25,25,39,41,13,12,150
`)
    );
    for (const release of [2016, 2018, 2021, 2023]) {
      const merged = econ.readIo({
        bytes: icio,
        format: 'csv',
        metadata: { ...metadata, year: 2010 },
        layout: { oecd_icio: { release, merge_subdivisions: true } },
      });
      verify(
        merged.national,
        { sectors: ['CHN/A', 'MEX/B'], final_demand: [75, 30], value_added: [60, 45] },
        'ICIO'
      );
      verify(econ.regional({ table: merged.table }), { exports: [10, 30] }, 'ICIO trade');
    }
    const wiod = {
      format: 'csv',
      layout: 'wiod2013',
      metadata: { ...metadata, year: 2011 },
      bytes: Array.from(
        encoder.encode(`2011,,,,ROU,USA,ROM,USA,TOT
,,,,1,1,37,37,GO
AtB,Farming,USA,1,20,0,10,20,50
AtB,Farming,ROM,1,20,5,70,5,100
VA,Value added,,,60,45,0,0,105
GO,Gross output,,,100,50,80,25,150
`)
      ),
    };
    verify(
      econ.readIo(wiod).national,
      { sectors: ['ROU/AtB', 'USA/AtB'], output: [100, 50] },
      'WIOD'
    );
    rejects('validation', () => econ.readIo({ ...wiod, metadata: { ...metadata, year: 2010 } }));
    for (const [format, rows] of [
      ['tsv', '20\t5\t70\t5\n20\t0\t10\t20'],
      ['text', '20 5 70 5\n20 0 10 20'],
    ]) {
      const file = econ.readIo({ ...axes, format, bytes: Array.from(encoder.encode(rows)) });
      verify(file.national, { output: [100, 50], value_added: [60, 45] }, format);
    }
  },
  'input-output bytes, trade, emissions and productivity'(econ) {
    const table = study(econ, csv);
    const region_map = { A: 'World', B: 'World' };
    const industry_map = { s: 'goods' };
    verify(
      econ.regional({ table, region_map, industry_map }),
      {
        regions: ['World'],
        table: { sectors: [{ region: 'World', industry: 'goods' }] },
        exports: [0],
        imports: [0],
        accounts: { value_added: [105] },
      },
      'combined accounts'
    );
    verify(
      econ.footprint({ table, region_map, industry_map, satellites }),
      {
        industries: ['goods'],
        accounts: [{ territorial: [22], consumption_total: 22 }],
      },
      'combined emissions'
    );
    rejects('validation', () => econ.regional({ table: { ...table, output: [99, 50] } }));
    rejects('validation', () => econ.footprint({ table, satellites, demand_shock: [[1]] }));
    rejects('validation', () => econ.readIo({ ...csv, sha256: files.zip.sha256 }));
    rejects('validation', () => econ.readIo({ ...csv, format: 'xlsx', sheet: files.xlsx.sheet }));
    rejects('validation', () => econ.readIo({ ...csv, bytes: [49, 44, 50, 10], sha256: null }));
  },
  'provider selection and reuse of a verified local file'(econ) {
    const request = {
      provider: 'oecd_icio',
      release: '2023',
      year: 2020,
      cache: [],
      replace: false,
      files: [
        {
          name: '2020.csv',
          bytes: csv.bytes,
          sha256: csv.sha256,
          source: 'synthetic',
          licence: 'CC0',
        },
      ],
    };
    const acquired = econ.ioCatalogue(request);
    verify(
      acquired,
      {
        releases: [{ provider: 'oecd_icio', release: '2023', first_year: 1995, last_year: 2020 }],
        manifest: [{ name: '2020.csv', sha256: csv.sha256 }],
        reused: [],
      },
      'ioCatalogue'
    );
    verify(
      econ.ioCatalogue({ ...request, cache: acquired.manifest }),
      { reused: ['2020.csv'] },
      'ioCatalogue cache'
    );
    rejects('validation', () => econ.ioCatalogue({ ...request, year: 2022 }));
  },
  'signed margins and reordering both axes of an unchanged technology'(econ) {
    // Row scales (2, 1/2, 1), column scales (2, 1, 1/2), reciprocal on negatives.
    const signed = {
      method: 'gras',
      sectors: ['A', 'B', 'C'],
      transactions: [
        [1, -2, 0],
        [0, -3, 4],
        [-1, 0, 0],
      ],
      row_targets: [3, -5, -0.5],
      column_targets: [3.5, -7, 1],
      tolerance: 1e-12,
    };
    verify(
      econ.balance(signed),
      {
        table: null,
        transactions: [
          [4, -1, 0],
          [0, -6, 1],
          [-0.5, 0, 0],
        ],
      },
      'GRAS'
    );
    rejects('validation', () => econ.balance({ ...signed, method: 'ras' }));
    const base = {
      sectors: ['A', 'B'],
      transactions: [
        [20, 5],
        [20, 0],
      ],
      final_demand: [75, 30],
    };
    const current = {
      sectors: ['B', 'A'],
      transactions: [
        [0, 22],
        [5.2, 22],
      ],
      final_demand: [30, 82.8],
    };
    verify(
      econ.decompose({ base, current }),
      { sectors: ['A', 'B'], technology: [0, 0], final_demand: [10, 2] },
      'additive'
    );
    verify(
      econ.decompose({ base, current, method: 'multiplicative' }),
      { technology: [1, 1], final_demand: [1.1, 1.04] },
      'multiplicative'
    );
  },
  'sparse demand, price dual and grouped output'(econ) {
    // Inverse rows are (50,5)/39 and (10,40)/39.
    const spec = {
      sectors: ['A', 'B'],
      coefficients: [
        { supplier: 0, purchaser: 0, value: 0.2 },
        { supplier: 0, purchaser: 1, value: 0.1 },
        { supplier: 1, purchaser: 0, value: 0.2 },
      ],
      columns: [0],
      transpose: false,
      aggregate_only: false,
      block_size: 1,
    };
    verify(
      econ.sparseIo(spec),
      { values: [[1.282051282051282, 0.2564102564102564]], residuals: [0] },
      'sparseIo'
    );
    verify(
      econ.sparseIo({ ...spec, transpose: true }),
      { values: [[1.282051282051282, 0.1282051282051282]] },
      'price dual'
    );
    verify(
      econ.sparseIo({ ...spec, aggregate_only: true, groups: ['G', 'G'] }),
      { groups: ['G'], values: [], totals: [[1.5384615384615385]] },
      'grouped'
    );
    rejects('validation', () => econ.sparseIo({ ...spec, columns: [2] }));
    // The dense inverse exceeds the Core workspace limit. Isolated sectors
    // beyond the leading two-by-two block have unit own responses.
    const large = {
      ...spec,
      sectors: Array.from({ length: 8001 }, (_, i) => `sector_${i}`),
      columns: [0, 8000],
      block_size: 2,
    };
    const selected = econ.sparseIo(large);
    verify(
      selected,
      {
        factor_nonzeros: 8003,
        fill_nonzeros: 0,
        factor_bytes: 3585216,
        totals: [[1.5384615384615385], [1]],
      },
      'selected sparse columns'
    );
    verify(selected.values[1][8000], 1, 'isolated own response');
    const all = { ...large, transpose: true, columns: null };
    rejects('validation', () => econ.sparseIo(all), /workspace/);
    const grouped = econ.sparseIo({ ...all, aggregate_only: true });
    verify(grouped, { dual_aggregation: true, values: [], residuals: [0] }, 'dual aggregation');
    verify(grouped.totals[0], [1.4102564102564104], 'grouped price response');
    verify(grouped.totals[8000], [1], 'isolated group');
  },
  'value added in a three-country processing chain'(econ) {
    const table = {
      metadata,
      sectors: [...axes.sectors, { region: 'C', industry: 's' }],
      uses: [...axes.uses, { region: 'C', category: 'f' }],
      transactions: [
        [0, 4, 0],
        [0, 0, 0],
        [0, 0, 0],
      ],
      demand: [
        [0, 0, 0],
        [0, 0, 10],
        [0, 0, 2],
      ],
    };
    verify(
      econ.valueChain({ table, exporter: 'B' }),
      {
        gross_exports: 10,
        world_exports: 14,
        vs: 4,
        vs_share: 0.4,
        dva: 6,
        fva: 4,
        terms: [6, 0, 0, 0, 0, 0, 4, 0, 0],
      },
      'processing exporter'
    );
    verify(econ.valueChain({ table, exporter: 'A' }), { vs1: 4 }, 'upstream exporter');
    verify(
      econ.valueChain({ table, exporter: 'C' }),
      { gross_exports: 0, vs_share: null, vax_ratio: null },
      'no exports'
    );
    rejects('validation', () => econ.valueChain({ table, exporter: 'D' }));
  },
  'input substitution and markup incidence'(econ) {
    // Symmetric no-intermediate economy from tests/reference/incidence.md.
    const table = {
      sectors: ['A', 'B'],
      transactions: [
        [0, 0],
        [0, 0],
      ],
      final_demand: [50, 50],
    };
    const spec = { scales: [0, 0.5, 1], step: 0.002, full: true };
    const response = econ.incidence({
      ...spec,
      network: { table, tolerance: 1e-13, household_elasticity: 2, productivity: [1, 0] },
    });
    verify(
      response,
      { linear: 0.5, curvature: 0.25, quadratic: 0.625, exact: 0.6201145069582775 },
      'substitution'
    );
    verify(response.full_hessian[0][1], -0.25, 'cross-productivity curvature');
    const wedge = econ.incidence({
      ...spec,
      network: { table, tolerance: 1e-13, markups: [2, 1], markup_shocks: [1, 0] },
    });
    verify(
      wedge,
      {
        output_gap: 0.0588915178281918,
        harberger: 0.06005662673977517,
        observed_wedge_curvature: -0.10676733642626697,
        allocative: -0.16666666666666666,
        exact: -0.26338251539014146,
      },
      'distorted frontier'
    );
  },
  'one competitive producer at unit elasticity'(econ) {
    const network = {
      table: { sectors: ['A'], transactions: [[0]], final_demand: [100] },
      productivity: [0.09531017980432493],
    };
    for (const solver of ['newton', 'fixed_point']) {
      const fit = econ.networkEquilibrium({ ...network, solver });
      verify(
        fit,
        {
          prices: [0.9090909090909091],
          wages: [1],
          quantities: [110],
          nominal_gdp: 100,
          real_gdp: 110,
        },
        solver
      );
      // The only household good absorbs all demand. With no intermediates
      // and no markup, all nominal income goes to the single primary factor.
      for (const [view, label, unit, value] of [
        ['quantities', 'A', 'USD', 110],
        ['markups', 'A', 'ratio', 1],
        ['household_shares', 'A', 'fraction', 1],
        ['wages', 'primary', 'ratio', 1],
        ['factor_payments', 'primary', 'USD', 100],
        ['endowments', 'primary', 'USD', 100],
      ]) {
        const chart = econ.exhibit({
          title: 'One-sector equilibrium',
          source: solver,
          x_label: 'Account',
          x_unit: 'index',
          data: { network: { fit, view, unit: 'USD' } },
        });
        verify(
          chart.panels[0].series[0],
          {
            variable: view,
            unit,
            x_labels: [label],
            y: [value],
          },
          view,
          1e-8
        );
      }
    }
    const incidence = { network, scales: [0, 0.5, 1], full: true, step: 0.001 };
    verify(
      econ.incidence(incidence),
      {
        revenue_domar: [1],
        cost_domar: [1],
        linear: 0.09531017980432493,
        exact: 0.09531017980432493,
        curvature: 0,
        output_gap: 0,
        harberger: 0,
      },
      'one-sector incidence'
    );
    rejects('validation', () => econ.networkEquilibrium({ ...network, markups: [0.5] }));
    rejects('validation', () => econ.incidence({ ...incidence, step: 0 }));
  },
};
