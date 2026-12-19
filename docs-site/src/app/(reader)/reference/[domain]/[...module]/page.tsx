import Link from 'next/link';
import { notFound } from 'next/navigation';
import { DocsPage, DocsTitle } from 'fumadocs-ui/layouts/docs/page';
import { ApiFilterBox, ApiLanguageToolbar } from '@/components/api-controls';
import {
  ApiCompletenessBanner,
  ApiLanguageSection,
  LanguagePills,
} from '@/components/api-reference';
import {
  getAllApiModuleParams,
  getApiDomain,
  getApiIndex,
  getApiModule,
} from '@/lib/api-docs';

export function generateStaticParams() {
  return getAllApiModuleParams();
}
export const dynamicParams = false;

export async function generateMetadata({
  params,
}: {
  params: Promise<{ domain: string; module: string[] }>;
}) {
  const { domain, module } = await params;
  const domainData = getApiDomain(domain);
  const mod = getApiModule(domain, module.join('/'));
  return {
    title: domainData && mod ? `${domainData.title}.${mod.title} API` : 'API Module',
    description: mod?.summary,
  };
}

export default async function ModuleReferencePage({
  params,
}: {
  params: Promise<{ domain: string; module: string[] }>;
}) {
  const { domain, module } = await params;
  const modulePath = module.join('/');
  const domainData = getApiDomain(domain);
  const mod = getApiModule(domain, modulePath);
  if (!domainData || !mod) notFound();
  const index = getApiIndex();

  const toc = [
    ...(mod.rust?.items ?? []).map((item) => ({
      title: `Rust · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
    ...(mod.python?.items ?? []).map((item) => ({
      title: `Python · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
    ...(mod.wasm?.items ?? []).map((item) => ({
      title: `WASM · ${item.name}`,
      url: `#${item.id}`,
      depth: 2,
    })),
  ];

  return (
    <DocsPage toc={toc} breadcrumb={{ enabled: false }} footer={{ enabled: false }}>
      <div id="main-content" className="api-header">
        <nav className="api-breadcrumb" aria-label="Breadcrumb">
          <Link href="/reference">API Reference</Link>
          <span aria-hidden="true">/</span>
          <Link href={`/reference/${domainData.id}`}>{domainData.title}</Link>
          <span aria-hidden="true">/</span>
          <span>{mod.title}</span>
        </nav>
        <div className="api-title-row">
          <DocsTitle>{mod.title}</DocsTitle>
          <LanguagePills languages={mod.languages} />
        </div>
        {mod.summary && <p className="page-intro">{mod.summary}</p>}
        <ApiCompletenessBanner index={index} />
        <div className="api-toolbar">
          <ApiLanguageToolbar available={mod.languages} />
          <ApiFilterBox
            targetSelector="#api-symbols-root"
            itemSelector="article.api-symbol"
          />
        </div>
      </div>

      {mod.parity && (mod.parity.excluded || mod.parity.constructors) && (
        <aside className="api-parity-note">
          <strong>Cross-language parity notes</strong>
          {mod.parity.js && (
            <p>
              WASM namespace: <code>{mod.parity.js}</code>
            </p>
          )}
          {mod.parity.excluded && (
            <p>
              Python-only symbols:{' '}
              {Object.entries(mod.parity.excluded).map(([name, reason], idx) => (
                <span key={name}>
                  {idx > 0 ? ', ' : ''}
                  <code>{name}</code> ({reason})
                </span>
              ))}
            </p>
          )}
        </aside>
      )}

      <div id="api-symbols-root">
        <ApiLanguageSection language="rust" data={mod.rust} />
        <ApiLanguageSection language="python" data={mod.python} />
        <ApiLanguageSection language="wasm" data={mod.wasm} />
      </div>
    </DocsPage>
  );
}
