'use client';

import { useEffect, useState } from 'react';
import { Search } from 'lucide-react';
import type { ApiLanguage } from '@/lib/api-docs';

export type ApiLangSelection = 'all' | ApiLanguage;

const STORAGE_KEY = 'fq-api-lang';
const OPTIONS: { id: ApiLangSelection; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'rust', label: 'Rust' },
  { id: 'python', label: 'Python' },
  { id: 'wasm', label: 'WASM / TS' },
];

export function ApiLanguageToolbar({ available }: { available: ApiLanguage[] }) {
  const [selected, setSelected] = useState<ApiLangSelection>('all');

  useEffect(() => {
    try {
      const saved = window.localStorage.getItem(STORAGE_KEY) as ApiLangSelection | null;
      if (saved && (saved === 'all' || available.includes(saved))) {
        setSelected(saved);
        document.documentElement.setAttribute('data-api-lang', saved);
        return;
      }
    } catch {
      // Ignore storage failures in restricted browsing modes.
    }
    setSelected('all');
    document.documentElement.setAttribute('data-api-lang', 'all');
  }, [available]);

  function choose(value: ApiLangSelection) {
    setSelected(value);
    document.documentElement.setAttribute('data-api-lang', value);
    try {
      window.localStorage.setItem(STORAGE_KEY, value);
    } catch {
      // Ignore storage failures.
    }
  }

  return (
    <div className="api-lang-tabs" role="tablist" aria-label="Filter API documentation by language">
      {OPTIONS.map((option) => {
        const enabled = option.id === 'all' || available.includes(option.id);
        if (!enabled) return null;
        const active = selected === option.id;
        return (
          <button
            key={option.id}
            type="button"
            role="tab"
            aria-selected={active}
            className={active ? 'api-lang-tab is-active' : 'api-lang-tab'}
            onClick={() => choose(option.id)}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

export function ApiFilterBox({
  targetSelector,
  itemSelector,
  placeholder = 'Filter symbols by name or summary…',
}: {
  targetSelector: string;
  itemSelector: string;
  placeholder?: string;
}) {
  const [query, setQuery] = useState('');
  const [matchCount, setMatchCount] = useState<number | null>(null);

  useEffect(() => {
    const root = document.querySelector(targetSelector);
    if (!root) return;
    const normalized = query.trim().toLowerCase();
    const nodes = root.querySelectorAll<HTMLElement>(itemSelector);
    let visible = 0;
    for (const node of nodes) {
      const text = node.dataset.filterText ?? node.textContent?.toLowerCase() ?? '';
      const matched = !normalized || text.includes(normalized);
      node.hidden = !matched;
      if (matched) visible += 1;

      const memberDetails = node.querySelectorAll<HTMLDetailsElement>('details.api-details');
      for (const details of memberDetails) {
        if (!normalized) {
          if (details.dataset.wasOpen !== undefined) {
            details.open = details.dataset.wasOpen === 'true';
            delete details.dataset.wasOpen;
          }
          continue;
        }
        const members = details.querySelectorAll<HTMLElement>('.api-member');
        const hasMemberMatch =
          matched &&
          Array.from(members).some((member) =>
            (member.textContent?.toLowerCase() ?? '').includes(normalized),
          );
        if (hasMemberMatch) {
          if (details.dataset.wasOpen === undefined) {
            details.dataset.wasOpen = String(details.open);
          }
          details.open = true;
        } else if (details.dataset.wasOpen !== undefined) {
          details.open = details.dataset.wasOpen === 'true';
          delete details.dataset.wasOpen;
        }
      }
    }
    setMatchCount(normalized ? visible : null);
  }, [query, targetSelector, itemSelector]);

  return (
    <div className="api-filter">
      <Search size={15} aria-hidden="true" />
      <input
        type="search"
        value={query}
        onChange={(event) => setQuery(event.target.value)}
        placeholder={placeholder}
        aria-label={placeholder}
      />
      {matchCount !== null && (
        <span className="api-filter-count" aria-live="polite">
          {matchCount} {matchCount === 1 ? 'match' : 'matches'}
        </span>
      )}
    </div>
  );
}
