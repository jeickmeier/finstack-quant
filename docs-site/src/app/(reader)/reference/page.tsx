import Link from 'next/link';
import { ArrowUpRight } from 'lucide-react';
import { DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { ApiFilterBox } from '@/components/api-controls';
import { ApiCompletenessBanner, LanguagePills } from '@/components/api-reference';
import { DocText } from '@/components/doc-text';
import { getApiIndex } from '@/lib/api-docs';
import { plainDocText } from '@/lib/doc-text';

export const metadata = {
  title: 'API Reference',
  description: 'Unified Rust, Python, and WebAssembly / TypeScript API reference for Finstack Quant.',
};

export default function ReferenceIndexPage() {
  const index = getApiIndex();
  const totalRust = index.domains.reduce((sum, d) => sum + d.counts.rust, 0);
  const totalPython = index.domains.reduce((sum, d) => sum + d.counts.python, 0);
  const totalWasm = index.domains.reduce((sum, d) => sum + d.counts.wasm, 0);

  return (
    <DocsPage full footer={{ enabled: false }}>
      <div id="main-content" className="api-header">
        <p className="section-eyebrow">Rust · Python · WASM / TypeScript</p>
        <DocsTitle>API Reference</DocsTitle>
        <p className="page-intro">
          Direct reference for every public crate, module, class, and function across Rust,
          Python, and WebAssembly. Names, conventions, and error kinds mirror the canonical Rust
          API.
        </p>
        <ApiCompletenessBanner index={index} />
      </div>

      <section className="api-quickstart-grid" aria-label="Language entry points">
        <div className="api-quickstart">
          <div className="api-quickstart-head">
            <span className="api-pill api-pill-rust">Rust</span>
            <small>{totalRust} items</small>
          </div>
          <pre>
            <code>{`use finstack_quant::core::money::Money;\nuse finstack_quant::core::currency::Currency;`}</code>
          </pre>
        </div>
        <div className="api-quickstart">
          <div className="api-quickstart-head">
            <span className="api-pill api-pill-python">Python</span>
            <small>{totalPython} items</small>
          </div>
          <pre>
            <code>{`from finstack_quant.core.money import Money\nfrom finstack_quant.core.currency import Currency`}</code>
          </pre>
        </div>
        <div className="api-quickstart">
          <div className="api-quickstart-head">
            <span className="api-pill api-pill-wasm">WASM / TS</span>
            <small>{totalWasm} items</small>
          </div>
          <pre>
            <code>{`import init, { core } from 'finstack-quant-wasm';\nawait init();\nconst m = new core.Money(100, new core.Currency('USD'));`}</code>
          </pre>
        </div>
      </section>

      <section className="api-error-map" aria-label="Cross-language error mapping">
        <h2>Error mapping</h2>
        <p>Every host maps the canonical Rust error kind consistently:</p>
        <table>
          <thead>
            <tr>
              <th>Rust kind</th>
              <th>Python exception</th>
              <th>WASM error</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td>
                <code>NotFound</code>
              </td>
              <td>
                <code>KeyError</code>
              </td>
              <td>
                <code>FinstackError</code> (<code>kind: &apos;not_found&apos;</code>)
              </td>
            </tr>
            <tr>
              <td>
                <code>Validation</code>
              </td>
              <td>
                <code>ValueError</code>
              </td>
              <td>
                <code>FinstackError</code> (<code>kind: &apos;validation&apos;</code>)
              </td>
            </tr>
            <tr>
              <td>
                <code>Computation</code>
              </td>
              <td>
                <code>RuntimeError</code>
              </td>
              <td>
                <code>FinstackError</code> (<code>kind: &apos;computation&apos;</code>)
              </td>
            </tr>
          </tbody>
        </table>
      </section>

      <section className="api-domains-section" aria-label="API domains">
        <div className="api-domains-bar">
          <h2>{index.domains.length} Domains</h2>
          <ApiFilterBox
            targetSelector="#api-domain-grid"
            itemSelector="[data-filter-text]"
            placeholder="Filter domains…"
          />
        </div>
        <div id="api-domain-grid" className="api-domain-grid">
          {index.domains.map((domain) => (
            <Link
              key={domain.id}
              href={`/reference/${domain.id}`}
              className="api-domain-card"
              data-filter-text={`${domain.id} ${domain.title} ${plainDocText(domain.summary)} ${domain.rust_crate ?? ''} ${domain.python_package} ${domain.modules.map((m) => `${m.path} ${m.title}`).join(' ')}`.toLowerCase()}
            >
              <div className="api-domain-card-head">
                <h3>{domain.title}</h3>
                <ArrowUpRight size={16} aria-hidden="true" />
              </div>
              <p className="api-domain-card-id">
                <code>{domain.id}</code>
              </p>
              <p className="api-domain-card-summary">
                <DocText text={domain.summary} />
              </p>
              <div className="api-domain-card-foot">
                <LanguagePills languages={domain.languages} />
                <small>
                  {Math.max(domain.counts.rust, domain.counts.python, domain.counts.wasm)} symbols
                  {domain.modules.length > 0
                    ? ` · ${domain.modules.length} ${domain.modules.length === 1 ? 'module' : 'modules'}`
                    : ''}
                </small>
              </div>
            </Link>
          ))}
        </div>
      </section>
    </DocsPage>
  );
}
