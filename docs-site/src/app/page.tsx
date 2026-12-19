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
import { SiteControls } from '@/components/site-controls';
import { getApiIndex } from '@/lib/api-docs';
import { getLessonLabs, getLessons, groups } from '@/lib/curriculum';

export default function OverviewPage() {
  const lessons = getLessons();
  const published = lessons.filter((lesson) => lesson.status === 'published').length;
  const labCount = new Set(lessons.flatMap(getLessonLabs)).size;
  const apiIndex = getApiIndex();
  const trackCount = groups.filter((group) => ['C', 'V'].includes(group.id)).length;

  return (
    <div className="program-shell">
      <header className="program-header">
        <BrandLink />
        <nav aria-label="Main navigation">
          <Link href="/reference">API Reference</Link>
          <a href="#curriculum">Analyst Program</a>
          <Link href="/labs">Labs</Link>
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
              Start with the Analyst Program for end-to-end market conventions and verified
              workflows, or jump straight into the unified API reference for crate, module, and
              symbol signatures.
            </p>
            <div className="hero-actions">
              <Link className="primary-link" href="/learn/1.1">
                Start the Analyst Program <ArrowRight size={18} aria-hidden="true" />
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
              <Link href="/learn/1.1" className="pathway-card">
                <div className="pathway-head">
                  <BookOpen size={18} aria-hidden="true" />
                  <strong>Analyst Program</strong>
                  <span>{String(lessons.length).padStart(2, '0')} units</span>
                </div>
                <p>
                  Guided lessons from money and curves to structured credit, risk, scenarios,
                  margin, and capstone PM reports.
                </p>
                <span className="pathway-cta">
                  Open lesson 1.1 <ArrowRight size={14} aria-hidden="true" />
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
            <strong>{lessons.length}</strong>
            <span>learning units</span>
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
            <strong>{String(labCount).padStart(2, '0')}</strong>
            <span>companion labs</span>
          </div>
          <div className="publication-fact">
            <span className="publication-dot" />
            <span>
              <strong>
                {published} of {lessons.length} published
              </strong>
              <small>
                {String(trackCount).padStart(2, '0')} specialist tracks
              </small>
            </span>
          </div>
        </div>

        <section
          id="api-reference"
          className="curriculum-section api-home-section"
          aria-labelledby="api-home-title"
        >
          <div className="curriculum-heading">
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
                <p className="api-domain-card-summary">{domain.summary}</p>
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
          id="curriculum"
          className="curriculum-section"
          aria-labelledby="curriculum-title"
        >
          <div className="curriculum-heading">
            <div>
              <p className="section-eyebrow">The Analyst Program</p>
              <h2 id="curriculum-title">Your course of work.</h2>
            </div>
            <p>
              Follow the common core, then deepen your practice in credit or volatility. Every
              lesson connects the market standard to a working calculation.
            </p>
          </div>
          <div className="curriculum-layout">
            <nav className="curriculum-rail" aria-label="Jump to a curriculum part">
              <span className="section-eyebrow">In this program</span>
              {groups.map((group) => (
                <a key={group.id} href={`#part-${group.id}`}>
                  <span>{group.label}</span>
                  <ArrowDown size={13} aria-hidden="true" />
                </a>
              ))}
              <Link className="rail-labs" href="/labs">
                <FlaskConical size={16} aria-hidden="true" />
                Browse the labs
              </Link>
            </nav>
            <div className="curriculum-groups">
              {groups.map((group) => {
                const items = lessons.filter((lesson) => lesson.part === group.id);
                return (
                  <section
                    className="curriculum-group"
                    id={`part-${group.id}`}
                    key={group.id}
                  >
                    <div className="group-heading">
                      <p className="section-eyebrow">
                        {group.label}
                        <span>
                          {items.length} {items.length === 1 ? 'unit' : 'units'}
                        </span>
                      </p>
                      <h3>{group.title}</h3>
                      <p>{group.description}</p>
                    </div>
                    <ol className="lesson-list">
                      {items.map((lesson) => (
                        <li key={lesson.id}>
                          <Link href={`/learn/${lesson.id}`}>
                            <span className="lesson-number">
                              {lesson.id === 'capstone' ? '↗' : lesson.id}
                            </span>
                            <span className="lesson-name">{lesson.title}</span>
                            <span className={`status status-${lesson.status}`}>
                              {lesson.status}
                            </span>
                            <ArrowUpRight
                              className="lesson-arrow"
                              size={17}
                              aria-hidden="true"
                            />
                          </Link>
                        </li>
                      ))}
                    </ol>
                  </section>
                );
              })}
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
              number. Run the labs, complete the exercises, and learn to explain what changes
              the result—and what does not.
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
