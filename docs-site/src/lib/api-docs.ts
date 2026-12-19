import { readFileSync } from 'node:fs';
import path from 'node:path';
import { cache } from 'react';

export type ApiLanguage = 'rust' | 'python' | 'wasm';

export type ApiParam = {
  name: string;
  type?: string;
  description: string;
};

export type ApiMember = {
  name: string;
  kind:
    | 'constructor'
    | 'method'
    | 'classmethod'
    | 'staticmethod'
    | 'property'
    | 'getter'
    | 'field'
    | 'variant'
    | 'constant';
  signature: string;
  summary: string;
  description?: string;
  params?: ApiParam[];
  returns?: string;
  errors?: string;
  examples?: string[];
};

export type ApiItem = {
  id: string;
  name: string;
  kind:
    | 'struct'
    | 'enum'
    | 'trait'
    | 'class'
    | 'function'
    | 'type'
    | 'exception'
    | 'constant';
  signature: string;
  summary: string;
  description?: string;
  params?: ApiParam[];
  returns?: string;
  errors?: string;
  notes?: string;
  examples?: string[];
  members?: ApiMember[];
  twins?: Partial<Record<ApiLanguage, string>>;
};

export type ApiModuleLanguageData = {
  import_path: string;
  summary: string;
  description: string;
  items: ApiItem[];
};

export type ApiModuleSummary = {
  path: string;
  title: string;
  summary: string;
  languages: ApiLanguage[];
  counts: Record<ApiLanguage, number>;
};

export type ApiDomainSummary = {
  id: string;
  title: string;
  summary: string;
  rust_crate: string | null;
  rust_import: string | null;
  python_package: string;
  wasm_namespace: string | null;
  languages: ApiLanguage[];
  counts: Record<ApiLanguage, number>;
  modules: ApiModuleSummary[];
};

export type ApiIndex = {
  generated_utc: string;
  rust_complete: boolean;
  python_complete: boolean;
  wasm_complete: boolean;
  domains: ApiDomainSummary[];
  symbol_routes: Record<string, string>;
};

export type ApiModuleData = {
  path: string;
  title: string;
  summary: string;
  languages: ApiLanguage[];
  rust: ApiModuleLanguageData | null;
  python: ApiModuleLanguageData | null;
  wasm: ApiModuleLanguageData | null;
  parity?: {
    js?: string;
    types?: Record<string, string>;
    constructors?: Record<string, string>;
    excluded?: Record<string, string>;
  };
};

export type ApiDomainData = {
  id: string;
  title: string;
  summary: string;
  description: string;
  rust_crate: string | null;
  rust_import: string | null;
  python_package: string;
  wasm_namespace: string | null;
  languages: ApiLanguage[];
  root: {
    rust: ApiModuleLanguageData | null;
    python: ApiModuleLanguageData | null;
    wasm: ApiModuleLanguageData | null;
  };
  modules: ApiModuleData[];
};

const EMPTY_INDEX: ApiIndex = {
  generated_utc: '',
  rust_complete: false,
  python_complete: false,
  wasm_complete: false,
  domains: [],
  symbol_routes: {},
};

export const getApiIndex = cache((): ApiIndex => {
  const file = path.join(process.cwd(), '.build', 'api', 'index.json');
  try {
    return JSON.parse(readFileSync(file, 'utf8')) as ApiIndex;
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') {
      return EMPTY_INDEX;
    }
    throw error;
  }
});

export const getApiDomain = cache((domain: string): ApiDomainData | null => {
  if (!/^[a-z][a-z0-9_]*$/.test(domain)) {
    return null;
  }
  const file = path.join(process.cwd(), '.build', 'api', 'domains', `${domain}.json`);
  try {
    return JSON.parse(readFileSync(file, 'utf8')) as ApiDomainData;
  } catch (error) {
    if (error instanceof Error && 'code' in error && error.code === 'ENOENT') {
      return null;
    }
    throw error;
  }
});

export function getApiModule(domain: string, modulePath: string): ApiModuleData | null {
  const data = getApiDomain(domain);
  if (!data) {
    return null;
  }
  return data.modules.find((mod) => mod.path === modulePath) ?? null;
}

export function getAllApiModuleParams(): { domain: string; module: string[] }[] {
  const index = getApiIndex();
  const params: { domain: string; module: string[] }[] = [];
  for (const domain of index.domains) {
    for (const mod of domain.modules) {
      params.push({ domain: domain.id, module: mod.path.split('/') });
    }
  }
  return params;
}

export function resolveApiSymbolHref(symbol: string): string | null {
  const index = getApiIndex();
  const direct = index.symbol_routes[symbol];
  if (direct) {
    return direct;
  }
  // Fallback to parent class/symbol (e.g. `...Bond.from_cashflows` -> `...Bond`).
  const lastDot = symbol.lastIndexOf('.');
  if (lastDot > 0) {
    const parentRoute = index.symbol_routes[symbol.slice(0, lastDot)];
    if (parentRoute) {
      return parentRoute;
    }
  }
  // Fallback to parent module page if symbol isn't directly indexed.
  if (symbol.startsWith('finstack_quant.')) {
    const parts = symbol.replace(/^finstack_quant\./, '').split('.');
    if (parts.length >= 2) {
      const domain = index.domains.find((d) => d.id === parts[0]);
      if (domain) {
        const modPath = parts.slice(1, -1).join('/');
        if (modPath && domain.modules.some((m) => m.path === modPath)) {
          return `/reference/${domain.id}/${modPath}`;
        }
        return `/reference/${domain.id}`;
      }
    }
  }
  return null;
}
