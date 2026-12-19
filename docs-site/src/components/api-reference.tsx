import { Info } from 'lucide-react';
import type {
  ApiIndex,
  ApiItem,
  ApiLanguage,
  ApiMember,
  ApiModuleLanguageData,
} from '@/lib/api-docs';

const LANG_LABELS: Record<ApiLanguage, string> = {
  rust: 'Rust',
  python: 'Python',
  wasm: 'WASM',
};

export function LanguagePills({ languages }: { languages: ApiLanguage[] }) {
  return (
    <span className="api-pills">
      {languages.map((lang) => (
        <span key={lang} className={`api-pill api-pill-${lang}`}>
          {LANG_LABELS[lang]}
        </span>
      ))}
    </span>
  );
}

export function ApiCompletenessBanner({ index }: { index: ApiIndex }) {
  if (index.rust_complete && index.python_complete && index.wasm_complete) {
    return null;
  }
  const missing: string[] = [];
  if (!index.rust_complete) missing.push('full Rust item signatures (rustdoc JSON)');
  if (!index.wasm_complete) missing.push('full WASM method signatures (pkg declarations)');
  if (!index.python_complete) missing.push('Python stubs');

  return (
    <aside className="api-banner" role="note">
      <Info size={16} aria-hidden="true" />
      <p>
        Showing available reference metadata. Run <code>mise run docs-site-api</code> to build{' '}
        {missing.join(' and ')}.
      </p>
    </aside>
  );
}

function MemberRow({ member, parentId }: { member: ApiMember; parentId: string }) {
  return (
    <div id={`${parentId}-${member.name}`} className="api-member">
      <div className="api-member-head">
        <span className="api-kind">{member.kind}</span>
        <code>{member.signature}</code>
      </div>
      {member.summary && <p className="api-member-summary">{member.summary}</p>}
      {member.params && member.params.length > 0 && (
        <ul className="api-member-params">
          {member.params.map((param) => (
            <li key={param.name}>
              <code>{param.name}</code>
              {param.type ? <span className="api-param-type">{param.type}</span> : null}
              <span> — {param.description}</span>
            </li>
          ))}
        </ul>
      )}
      {member.returns && (
        <p className="api-member-meta">
          <strong>Returns:</strong> {member.returns}
        </p>
      )}
      {member.errors && (
        <p className="api-member-meta">
          <strong>Errors:</strong> {member.errors}
        </p>
      )}
    </div>
  );
}

export function ApiSymbolCard({
  item,
  language,
  codeLang,
}: {
  item: ApiItem;
  language: ApiLanguage;
  codeLang: string;
}) {
  const twins = item.twins ? Object.entries(item.twins) : [];
  const memberNames = item.members?.map((m) => m.name).join(' ') ?? '';
  const filterText = `${item.name} ${item.summary} ${item.signature} ${memberNames} ${language}`.toLowerCase();

  return (
    <article
      id={item.id}
      className={`api-symbol api-lang-block api-lang-${language}`}
      data-filter-text={filterText}
    >
      <header className="api-symbol-header">
        <div className="api-symbol-title">
          <span className={`api-pill api-pill-${language}`}>{LANG_LABELS[language]}</span>
          <span className="api-kind">{item.kind}</span>
          <h3>{item.name}</h3>
        </div>
        {twins.length > 0 && (
          <div className="api-twins" aria-label="Equivalent names in other languages">
            {twins.map(([lang, twin]) => (
              <span key={lang} className="api-twin">
                {LANG_LABELS[lang as ApiLanguage]}: <code>{twin}</code>
              </span>
            ))}
          </div>
        )}
      </header>
      <pre className="api-signature">
        <code className={`language-${codeLang}`}>{item.signature}</code>
      </pre>
      {item.summary && <p className="api-summary">{item.summary}</p>}
      {item.description && <p className="api-description">{item.description}</p>}

      {item.params && item.params.length > 0 && (
        <div className="api-subsection">
          <h4>Parameters</h4>
          <table className="api-param-table">
            <thead>
              <tr>
                <th>Name</th>
                <th>Type</th>
                <th>Description</th>
              </tr>
            </thead>
            <tbody>
              {item.params.map((param) => (
                <tr key={param.name}>
                  <td>
                    <code>{param.name}</code>
                  </td>
                  <td>{param.type ? <code>{param.type}</code> : '—'}</td>
                  <td>{param.description}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {item.returns && (
        <div className="api-subsection">
          <h4>Returns</h4>
          <p>{item.returns}</p>
        </div>
      )}

      {item.errors && (
        <div className="api-subsection">
          <h4>{language === 'python' ? 'Raises' : language === 'wasm' ? 'Throws' : 'Errors'}</h4>
          <p>{item.errors}</p>
        </div>
      )}

      {item.examples && item.examples.length > 0 && (
        <details className="api-details">
          <summary>
            Examples ({item.examples.length})
          </summary>
          <div className="api-examples">
            {item.examples.map((example, idx) => (
              <pre key={idx}>
                <code className={`language-${codeLang}`}>{example}</code>
              </pre>
            ))}
          </div>
        </details>
      )}

      {item.members && item.members.length > 0 && (
        <details className="api-details" open={item.members.length <= 6}>
          <summary>Members ({item.members.length})</summary>
          <div className="api-members">
            {item.members.map((member) => (
              <MemberRow
                key={`${member.kind}-${member.name}`}
                member={member}
                parentId={item.id}
              />
            ))}
          </div>
        </details>
      )}
    </article>
  );
}

export function ApiLanguageSection({
  language,
  data,
  complete = true,
  hasSubmodules = false,
}: {
  language: ApiLanguage;
  data: ApiModuleLanguageData | null;
  complete?: boolean;
  hasSubmodules?: boolean;
}) {
  if (!data) return null;
  const codeLang = language === 'wasm' ? 'typescript' : language;

  return (
    <section
      className={`api-lang-section api-lang-block api-lang-${language}`}
      aria-label={`${LANG_LABELS[language]} API`}
    >
      <div className="api-section-head">
        <span className={`api-pill api-pill-${language}`}>{LANG_LABELS[language]}</span>
        <code className="api-import-path">{data.import_path}</code>
        <span className="api-item-count">
          {data.items.length} {data.items.length === 1 ? 'symbol' : 'symbols'}
        </span>
      </div>
      {data.summary && <p className="api-section-summary">{data.summary}</p>}
      {data.items.length === 0 ? (
        hasSubmodules ? null : (
          <p className="api-empty-note">
            {language === 'rust' && !complete
              ? 'No item signatures loaded yet. Run `mise run docs-site-api` to generate full Rustdoc JSON.'
              : 'No public symbols directly exported at this path.'}
          </p>
        )
      ) : (
        <div className="api-symbol-list">
          {data.items.map((item) => (
            <ApiSymbolCard key={item.id} item={item} language={language} codeLang={codeLang} />
          ))}
        </div>
      )}
    </section>
  );
}
