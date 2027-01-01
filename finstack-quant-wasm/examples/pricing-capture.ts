import { core, models, valuations, type PathDataset, type TreeDataset } from 'finstack-quant-wasm';

const ink = '#17364d';
const teal = '#087968';
const orange = '#b54e12';
const usd = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' });

/**
 * Plot one named coordinate using each retained path's own knots.
 * @param data - Pricing paths with state observations.
 * @param field - Name of the state coordinate to chart.
 * @param label - Caption describing the coordinate and its units.
 * @param count - Maximum number of trajectories to display, defaulting to twelve.
 * @returns An HTML figure with an inline SVG and markers for exercise decisions.
 * @throws Error if the selected factor or its state values are missing.
 */
export function trajectories(data: PathDataset, field: string, label: string, count = 12) {
  const paths = data.paths.slice(0, count);
  const offset = data.factors.findIndex((factor) => factor.name === field);
  if (offset < 0 || !paths.length) throw new Error(`Missing state for ${field}`);
  const stride = data.factors.length;
  let lo = Infinity;
  let hi = -Infinity;
  let start = Infinity;
  let end = -Infinity;
  for (const { times, states } of paths) {
    if (!times.length || states.length !== times.length * stride) {
      throw new Error(`Missing state for ${field}`);
    }
    start = Math.min(start, times[0]);
    end = Math.max(end, times[times.length - 1]);
    for (let i = offset; i < states.length; i += stride) {
      lo = Math.min(lo, states[i]);
      hi = Math.max(hi, states[i]);
    }
  }
  const x = (t: number) => (start === end ? 296 : 56 + 480 * ((t - start) / (end - start)));
  const y = (v: number) => (lo === hi ? 108 : 18 + 180 * ((hi - v) / (hi - lo)));

  const lines = paths.map((path, i) => {
    if (path.times.length === 1) {
      return `<circle cx="${x(path.times[0])}" cy="${y(path.states[offset])}" r="3" fill="${i ? ink : teal}">
        <title>Path ${path.path_id}</title></circle>`;
    }
    const points = path.times.map((t, step) => `${x(t)},${y(path.states[step * stride + offset])}`);
    return `<polyline fill="none" points="${points.join(' ')}"
        stroke="${i ? ink : teal}" stroke-width="${i ? 1 : 2.5}" opacity="${i ? 0.28 : 1}">
        <title>Path ${path.path_id}</title></polyline>`;
  });
  const stops = paths.flatMap((path) =>
    path.events
      .filter((e) => e.kind === 'exercise')
      .map(
        (
          e
        ) => `<circle cx="${x(e.time)}" cy="${y(path.states[e.step * stride + offset])}" r="4" fill="${orange}">
        <title>Path ${path.path_id} • Exercise at ${e.time.toFixed(2)} years</title></circle>`
      )
  );

  const caption = label.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  return `<figure><figcaption>${caption} · Path ${paths[0].path_id} in teal</figcaption>
    <svg viewBox="0 0 552 240">
      <path d="M56 18 V198 H536" fill="none" stroke="#afc1cb"/>
      <text x="49" y="${y(hi) + 5}" text-anchor="end">${hi.toPrecision(3)}</text>
      ${lo === hi ? '' : `<text x="49" y="197" text-anchor="end">${lo.toPrecision(3)}</text>`}
      ${start === end ? '' : `<text x="56" y="220">${start}</text>`}
      <text x="${x(end)}" y="220" text-anchor="${start === end ? 'middle' : 'end'}">${end.toFixed(2)} years</text>
      ${lines.reverse().join('')}${stops.join('')}
    </svg></figure>`;
}

/** Count physical trajectories in each discounted payoff bucket, including zeros. */
function distribution(data: PathDataset) {
  if (!data.distribution) throw new Error('Missing payoff distribution');
  const { min: lo, max: hi, count } = data.distribution;
  const counts = Array<number>(20).fill(0);
  const width = (hi - lo || 1) / counts.length;
  for (const { pv } of data.paths)
    counts[Math.min(counts.length - 1, Math.floor((pv - lo) / width))]++;
  const largest = Math.max(...counts);
  const bars = counts.map((n, i) => {
    const height = (110 * n) / largest;
    return `<rect x="${34 + 24 * i}" y="${126 - height}" width="22" height="${height}" fill="${teal}">
      <title>${n} paths from ${usd.format(lo + i * width)}</title></rect>`;
  });
  return `<figure><figcaption>Discounted call payoff · All ${count} paths</figcaption>
    <svg viewBox="0 0 552 164"><text x="28" y="25" text-anchor="end">${largest}</text>
      ${bars.join('')}<text x="34" y="148">${usd.format(lo)}</text>
      <text x="514" y="148" text-anchor="end">${usd.format(hi)}</text>
    </svg></figure>`;
}

/** Use the dated cashflow projection and link a single path by its physical ID. */
function payments(data: PathDataset) {
  const first = data.paths[0];
  if (first.draw_spread_attribution == null) throw new Error('Missing draw spread attribution');
  const { columns } = data.cashflowsTable();
  const column = (name: string) => {
    const col = columns.find((c) => c.name === name);
    if (!col) throw new Error(`Missing column ${name}`);
    return col.data.values;
  };
  const dates = column('payment_date');
  const items = column('component');
  const amounts = column('amount');
  const rows = column('path_id').flatMap((id, i) =>
    Number(id) === first.path_id
      ? [
          `<tr><td>${dates[i]}</td><td>${items[i]}</td><td>${usd.format(Number(amounts[i]))}</td></tr>`,
        ]
      : []
  );
  if (!rows.length) throw new Error('Missing cashflows');
  return `<figure><figcaption>Path ${first.path_id} · Draw spread attribution ${usd.format(first.draw_spread_attribution)}</figcaption>
    <table><thead><tr><th>Date</th><th>Component</th><th>Contractual cash</th></tr></thead>
    <tbody>${rows.slice(0, 6).join('')}</tbody></table></figure>`;
}

/** Position the nodes by level and spot rank. Keep the original IDs for joining edges. */
function equityTree(tree: TreeDataset) {
  const positions = new Map<string, { x: number; y: number }>();
  const boxes: string[] = [];
  const height = 92 * (tree.end_step + 1);
  const width = 210 * (tree.end_step - tree.start_step + 1);
  for (let step = tree.start_step; step <= tree.end_step; ++step) {
    const level = tree.nodes
      .filter((n) => n.step === step)
      .sort((a, b) => Number(b.spot) - Number(a.spot));
    level.forEach((node, rank) => {
      if (node.spot == null || node.value == null) throw new Error('Missing equity node');
      const x = 105 + 210 * (step - tree.start_step);
      const y = height / 2 + 92 * (rank - (level.length - 1) / 2);
      positions.set(`${step}/${node.index}`, { x, y });
      const fill =
        node.decision === 'exercise' ? orange : node.decision === 'maturity' ? ink : teal;
      boxes.push(`<g transform="translate(${x},${y})" text-anchor="middle" fill="white">
        <rect x="-56" y="-31" width="112" height="62" rx="8" fill="${fill}"/>
        <text y="-13">Spot ${node.spot.toFixed(2)}</text>
        <text y="4">Put ${node.value.toFixed(2)}</text>
        <text y="21">${node.decision}</text></g>`);
    });
  }
  const edges = tree.edges.map((edge) => {
    const a = positions.get(`${edge.step}/${edge.parent}`);
    const b = positions.get(`${edge.step + 1}/${edge.child}`);
    if (!a || !b) throw new Error('Edge outside captured window');
    return `<line x1="${a.x}" y1="${a.y}" x2="${b.x}" y2="${b.y}" stroke="#99acbc"/>
      <text x="${(a.x + b.x) / 2}" y="${(a.y + b.y) / 2 + 4}" text-anchor="middle"
        stroke="white" stroke-width="5" paint-order="stroke">${(100 * edge.probability).toFixed(1)}%</text>`;
  });
  return `<svg viewBox="0 0 ${width} ${height}">${edges.join('')}${boxes.join('')}</svg>`;
}

/** Run four small valuations after WASM initialization and render their captured data. */
export function pricingReport(): string {
  const call = models.monteCarlo.priceHeston(
    {
      spot: 100,
      strike: 100,
      rate: 0.05,
      dividend_yield: 0,
      time_to_expiry: 1,
      option_type: 'call',
    },
    { v0: 0.04, kappa: 2, theta: 0.04, vol_of_vol: 0.3, rho: -0.7 },
    {
      time_grid: { type: 'uniform', expiry: 1, num_steps: 24 },
      num_paths: 512,
      seed: '17',
      currency: 'USD',
      antithetic: false,
      use_parallel: false,
      capture: { mode: 'all' },
    }
  );
  const policy = new models.monteCarlo.LsmcPricer({
    time_grid: { type: 'uniform', expiry: 1, num_steps: 12 },
    exercise_at_start: false,
    training_paths: 1024,
    num_paths: 1024,
    seed: '17',
    currency: 'USD',
  });
  const held = policy.priceAmerican(
    {
      spot: 95,
      strike: 100,
      rate: 0.05,
      dividend_yield: 0,
      time_to_expiry: 1,
      volatility: 0.2,
      option_type: 'put',
    },
    { mode: 'sample', count: 32, seed: '43', events: true }
  );
  policy.free();

  const asOf = '2024-01-01';
  const market = new core.MarketContext();
  const discount = core.DiscountCurve.flat('USD-OIS', asOf, 0.05, 'act_365f');
  const hazard = core.HazardCurve.fromDates(
    'CREDIT',
    asOf,
    [
      ['2025-01-01', 0.04],
      ['2027-01-01', 0.1],
      ['2029-01-01', 0.14],
    ],
    'act_365f',
    0.4
  );
  market.insert(discount).insert(hazard).insertPrice('EQ', 95, 'USD');
  const snapshot = market.toJson();
  discount.free();
  hazard.free();
  market.free();

  const example = valuations.instruments.RevolvingCredit.example();
  const facility = example
    .toBuilder()
    .creditCurveId('CREDIT')
    .rate({ fixed: { rate: '0.06' } })
    .drawRepaySpec({
      stochastic: {
        utilization_process: { mean_reverting: { theta: 0.6, kappa: 1, sigma: 0.25 } },
        mc_config: {
          credit_spread_process: {
            market_anchored: { credit_curve_id: 'CREDIT', kappa: 0.5, implied_vol: 0.4 },
          },
          util_credit_corr: 0.5,
        },
      },
    })
    .instrumentPricingOverrides({
      model_config: { mc_paths: 64, mc_antithetic: true, mc_seed_scenario: 'capture-example' },
    })
    .build();
  example.free();
  const loan = facility.price(snapshot, asOf, 'monte_carlo_three_factor', [], {
    instrument_pricing_overrides: { model_config: { mc_paths: 64, mc_antithetic: true } },
    capture: { paths: { mode: 'sample', count: 12, seed: '43', cashflows: true } },
  });
  facility.free();

  const put = valuations.instruments.EquityOption.builder()
    .id('PUT')
    .underlyingTicker('EQ')
    .spotId('EQ')
    .strike(100)
    .optionType('put')
    .exerciseStyle('american')
    .expiry('2024-12-31')
    .dayCount(core.DayCount.act365f())
    .settlement('cash')
    .quantity(1)
    .currency('USD')
    .discountCurveId('USD-OIS')
    .volSurfaceId('VOL')
    .build();
  const option = put.price(snapshot, asOf, 'tree', [], {
    instrument_pricing_overrides: {
      market_quotes: { implied_volatility: 0.2 },
      model_config: { tree_steps: 3 },
    },
    capture: { tree: { start_step: 0, levels: 4, max_nodes: 10 } },
  });
  put.free();

  const heston = call.capture?.paths;
  const exercise = held.capture?.paths;
  const draws = loan.capture?.paths;
  const tree = option.capture?.tree;
  if (!heston || !exercise || !draws || !tree) throw new Error('Missing requested pricing capture');

  return `<!doctype html><html lang="en"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1"><title>Inside a price</title>
    <style>
      body{max-width:1100px;margin:auto;padding:2rem;color:${ink};font:16px/1.5 system-ui}
      section{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,390px),1fr));gap:1rem}
      figure{margin:0;padding:1rem;border:1px solid #dbe5ea;border-radius:10px}
      figcaption{font-weight:600;margin-bottom:1rem}svg,table{width:100%}svg{font-size:13px}
      table{text-align:left;font-size:14px}td:last-child,th:last-child{text-align:right}
      article{overflow-x:auto}article svg{min-width:680px}figure,article{break-inside:avoid}
      td{border-top:1px solid #dbe5ea;font-variant-numeric:tabular-nums}
    </style><h1>Inside a price</h1>
    <h2>Heston call · ${usd.format(Number(call.estimate.mean.amount))}</h2>
    <p>The same twelve paths appear in both panels. Orange dots mark exercise at expiry.</p>
    <section>${trajectories(heston, 'spot', 'Spot (USD)')}${trajectories(heston, 'variance', 'Annualized variance')}</section>
    <h2>Call payoffs and American put decisions</h2>
    <p>The put is worth ${usd.format(Number(held.estimate.mean.amount))} on the held-out pricing run.
       The chart shows 32 sampled paths, with exercise marked in orange.</p>
    <section>${distribution(heston)}${trajectories(exercise, 'spot', 'Put spot (USD)', 32)}</section>
    <h2>Revolving credit</h2><p>The first six cashflows belong to the highlighted path.</p>
    <section>${trajectories(draws, 'utilization', 'Fraction drawn')}${payments(draws)}</section>
    <h2>American put · Three-step tree</h2>
    <p>Conditional branch probabilities connect USD spot and option values. Orange marks immediate exercise.</p>
    <article>${equityTree(tree)}</article></html>`;
}
