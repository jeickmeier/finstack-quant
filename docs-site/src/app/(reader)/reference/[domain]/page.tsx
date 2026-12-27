import Link from 'next/link';
import { notFound } from 'next/navigation';
import { ArrowUpRight } from 'lucide-react';
import { DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { ApiFilterBox, ApiLanguageToolbar } from '@/components/api-controls';
import {
  ApiCompletenessBanner,
  ApiLanguageSection,
  LanguagePills,
} from '@/components/api-reference';
import { DocText } from '@/components/doc-text';
import { getApiDomain, getApiIndex } from '@/lib/api-docs';
import { plainDocText } from '@/lib/doc-text';

export function generateStaticParams() {
  return getApiIndex().domains.map((domain) => ({ domain: domain.id }));
}
export const dynamicParams = false;

export async function generateMetadata({ params }: { params: Promise<{ domain: string }> }) {
  const data = getApiDomain((await params).domain);
  return {
    title: data ? `${data.title} API` : 'API Domain',
    description: data && plainDocText(data.summary),
  };
}

export default async function DomainReferencePage({
  params,
}: {
  params: Promise<{ domain: string }>;
}) {
  const { domain } = await params;
  const data = getApiDomain(domain);
  if (!data) notFound();
  const index = getApiIndex();
  const hasRootItems = Boolean(
    data.root.rust?.items.length ||
      data.root.python?.items.length ||
      data.root.wasm?.items.length,
  );
  const toc = [
    ...(data.root.rust?.items ?? []).map((item) => ({
      title: `Rust · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
    ...(data.root.python?.items ?? []).map((item) => ({
      title: `Python · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
    ...(data.root.wasm?.items ?? []).map((item) => ({
      title: `WASM · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
  ];

  return (
    <DocsPage
      toc={toc}
      full={toc.length === 0}
      breadcrumb={{ enabled: false }}
      footer={{ enabled: false }}
    >
      <div id="main-content" className="api-header">
        <nav className="api-breadcrumb" aria-label="Breadcrumb">
          <Link href="/reference">API Reference</Link>
          <span aria-hidden="true">/</span>
          <span>{data.title}</span>
        </nav>
        <div className="api-title-row">
          <DocsTitle>{data.title}</DocsTitle>
          <LanguagePills languages={data.languages} />
        </div>
        <p className="page-intro">
          <DocText text={data.summary} />
        </p>
        <ApiCompletenessBanner index={index} />

        <div className="api-imports-row">
          {data.rust_import && (
            <span>
              Rust: <code>{data.rust_import}</code>
            </span>
          )}
          <span>
            Python: <code>{data.python_package}</code>
          </span>
          {data.wasm_namespace && (
            <span>
              WASM: <code>{data.wasm_namespace}</code>
            </span>
          )}
        </div>
      </div>

      {data.modules.length > 0 && (
        <section className="api-modules-section" aria-label="Submodules">
          <div className="api-domains-bar">
            <h2>Submodules ({data.modules.length})</h2>
            <ApiFilterBox
              targetSelector="#api-module-list"
              itemSelector="[data-filter-text]"
              placeholder="Filter modules…"
            />
          </div>
          <div id="api-module-list" className="api-module-grid">
            {data.modules.map((mod) => (
              <Link
                key={mod.path}
                href={`/reference/${data.id}/${mod.path}`}
                className="api-module-card"
                data-filter-text={`${mod.path} ${mod.title} ${plainDocText(mod.summary)}`.toLowerCase()}
              >
                <div className="api-domain-card-head">
                  <code>{mod.title}</code>
                  <ArrowUpRight size={15} aria-hidden="true" />
                </div>
                {mod.summary && (
                  <p>
                    <DocText text={mod.summary} />
                  </p>
                )}
                <LanguagePills languages={mod.languages} />
              </Link>
            ))}
          </div>
        </section>
      )}

      {hasRootItems && (
        <section className="api-root-symbols" aria-label="Top-level symbols">
          <div className="api-toolbar">
            <ApiLanguageToolbar available={data.languages} />
            <ApiFilterBox
              targetSelector="#api-symbols-root"
              itemSelector="article.api-symbol"
            />
          </div>
          <div id="api-symbols-root">
            <ApiLanguageSection
              language="rust"
              data={data.root.rust}
              complete={index.rust_complete}
              hasSubmodules={data.modules.length > 0}
            />
            <ApiLanguageSection
              language="python"
              data={data.root.python}
              hasSubmodules={data.modules.length > 0}
            />
            <ApiLanguageSection
              language="wasm"
              data={data.root.wasm}
              hasSubmodules={data.modules.length > 0}
            />
          </div>
        </section>
      )}
    </DocsPage>
  );
}
