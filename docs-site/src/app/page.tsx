import Link from 'next/link';
import {
  ArrowDown,
  ArrowRight,
  ArrowUpRight,
  BookOpen,
  Code2,
  FlaskConical,
} from 'lucide-react';
import { LanguagePills } from '@/components/api-reference';
import { BrandLink } from '@/components/brand';
import { DocText } from '@/components/doc-text';
import { SiteControls } from '@/components/site-controls';
import { getApiIndex } from '@/lib/api-docs';
import { getLevels, getNotebooks, notebookHref, plainTitle } from '@/lib/notebooks';

export default function OverviewPage() {
  const levels = getLevels();
  const notebooks = getNotebooks();
  const apiIndex = getApiIndex();

  return (
    <div className="program-shell">
      <header className="program-header">
        <BrandLink />
        <nav aria-label="Main navigation">
          <Link href="/reference">API Reference</Link>
          <Link href="/notebooks">Notebooks</Link>
          <Link href="/docs/setup">Setup</Link>
        </nav>
        <SiteControls />
      </header>

      <main id="main-content">
        <section className="program-hero" aria-labelledby="program-title">
          <div className="hero-copy">
            <p className="section-eyebrow">
              <span className="eyebrow-rule" /> Finstack Quant · Documentation
            </p>
            <h1 id="program-title">
              Learn the craft.
              <br />
              <em>Reference the API.</em>
            </h1>
            <p className="hero-description">
              One deterministic financial engine across Rust, Python, and WebAssembly.
            </p>
            <p className="hero-detail">
              Start with the notebooks for worked examples, market conventions and charts, or go
              straight to the API reference for crate, module and symbol signatures.
            </p>
            <div className="hero-actions">
              <Link className="primary-link" href={notebookHref(notebooks[0].slug)}>
                Open the first notebook <ArrowRight size={18} aria-hidden="true" />
              </Link>
              <Link className="secondary-link" href="/reference">
                Browse API Reference <Code2 size={18} aria-hidden="true" />
              </Link>
            </div>
            <Link className="text-link hero-setup-link" href="/docs/setup">
              Set up your workspace <ArrowUpRight size={15} aria-hidden="true" />
            </Link>
          </div>

          <aside className="book-journey" aria-label="Two documentation pathways">
            <div className="journey-label">
              <span>Two entry points</span>
              <span>Rust · Python · WASM</span>
            </div>
            <div className="pathway-cards">
              <Link href="/notebooks" className="pathway-card">
                <div className="pathway-head">
                  <BookOpen size={18} aria-hidden="true" />
                  <strong>Notebooks</strong>
                  <span>{notebooks.length} notebooks</span>
                </div>
                <p>
                  Worked examples from money and curves to structured credit, portfolio risk,
                  scenarios, margin and reporting.
                </p>
                <span className="pathway-cta">
                  Browse the notebooks <ArrowRight size={14} aria-hidden="true" />
                </span>
              </Link>

              <Link href="/reference" className="pathway-card">
                <div className="pathway-head">
                  <Code2 size={18} aria-hidden="true" />
                  <strong>API Reference</strong>
                  <span>{String(apiIndex.domains.length).padStart(2, '0')} domains</span>
                </div>
                <p>
                  Complete module and symbol documentation across Rust crates, Python stubs,
                  and WASM / TypeScript declarations with parity links.
                </p>
                <span className="pathway-cta">
                  Explore API domains <ArrowRight size={14} aria-hidden="true" />
                </span>
              </Link>
            </div>
            <div className="journey-foot">
              <span>Deterministic. Cross-language.</span>
              <FlaskConical size={16} aria-hidden="true" />
            </div>
          </aside>
        </section>

        <div className="program-facts" aria-label="Documentation at a glance">
          <div>
            <strong>{notebooks.length}</strong>
            <span>notebooks</span>
          </div>
          <div>
            <strong>{apiIndex.domains.length}</strong>
            <span>API domains</span>
          </div>
          <div>
            <strong>03</strong>
            <span>languages (Rust · Python · WASM)</span>
          </div>
          <div>
            <strong>{String(levels.length).padStart(2, '0')}</strong>
            <span>levels, in reading order</span>
          </div>
        </div>

        <section
          id="api-reference"
          className="levels-section api-home-section"
          aria-labelledby="api-home-title"
        >
          <div className="levels-heading">
            <div>
              <p className="section-eyebrow">API Reference</p>
              <h2 id="api-home-title">Direct lookup for builders.</h2>
            </div>
            <div>
              <p>
                Every domain mirrors the canonical Rust crate structure across Python and
                WebAssembly. Filter by language, inspect signatures, and follow parity links.
              </p>
              <Link className="text-link api-home-all" href="/reference">
                Open full API reference <ArrowRight size={15} aria-hidden="true" />
              </Link>
            </div>
          </div>

          <div className="api-domain-grid api-home-grid">
            {apiIndex.domains.map((domain) => (
              <Link
                key={domain.id}
                href={`/reference/${domain.id}`}
                className="api-domain-card"
              >
                <div className="api-domain-card-head">
                  <h3>{domain.title}</h3>
                  <ArrowUpRight size={16} aria-hidden="true" />
                </div>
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

        <section
          id="notebooks"
          className="levels-section"
          aria-labelledby="notebooks-title"
        >
          <div className="levels-heading">
            <div>
              <p className="section-eyebrow">Notebooks</p>
              <h2 id="notebooks-title">Learn by working an example.</h2>
            </div>
            <p>
              Read the levels in order, or choose a group by topic or role. Every page shows its
              inputs, code and results.
            </p>
          </div>
          <div className="levels-layout">
            <nav className="levels-rail" aria-label="Jump to a level">
              <span className="section-eyebrow">Levels</span>
              {levels.map((level, index) => (
                <a key={level.title} href={`#level-${index + 1}`}>
                  <span>{level.title}</span>
                  <ArrowDown size={13} aria-hidden="true" />
                </a>
              ))}
            </nav>
            <div className="levels-groups">
              {levels.map((level, index) => (
                <section className="levels-group" id={`level-${index + 1}`} key={level.title}>
                  <div className="group-heading">
                    <h3>{level.title}</h3>
                    <p>{level.summary}</p>
                  </div>
                  {level.groups.map((group) => (
                    <div key={group.title}>
                      {level.groups.length > 1 && <h4 className="section-eyebrow">{group.title}</h4>}
                      <ol className="level-list">
                        {group.notebooks.map((notebook) => (
                          <li key={notebook.slug}>
                            <Link href={notebookHref(notebook.slug)}>
                              <span className="level-item">{plainTitle(notebook.title)}</span>
                              <ArrowUpRight className="level-arrow" size={17} aria-hidden="true" />
                            </Link>
                          </li>
                        ))}
                      </ol>
                    </div>
                  ))}
                </section>
              ))}
            </div>
          </div>
        </section>

        <section className="practice-note">
          <p className="section-eyebrow">A working education</p>
          <div>
            <h2>
              The output is only
              <br />
              part of the answer.
            </h2>
            <p>
              Dates, units, market conventions, and model assumptions belong beside every
              number. Run the notebooks, change an input, and learn to explain what moves the
              result and what does not.
            </p>
            <Link href="/docs/setup">
              Prepare your workspace <ArrowRight size={17} aria-hidden="true" />
            </Link>
          </div>
        </section>
      </main>

      <footer className="program-footer">
        <BrandLink />
        <p>Markets, made explicit.</p>
        <Link href="#api-reference">API Reference ↑</Link>
      </footer>
    </div>
  );
}
