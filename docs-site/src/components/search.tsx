'use client';

import { useDocsSearch } from 'fumadocs-core/search/client';
import { staticClient } from 'fumadocs-core/search/client/orama-static';
import {
  SearchDialog,
  SearchDialogClose,
  SearchDialogContent,
  SearchDialogFooter,
  SearchDialogHeader,
  SearchDialogIcon,
  SearchDialogInput,
  SearchDialogList,
  SearchDialogOverlay,
} from 'fumadocs-ui/components/dialog/search';
import type { SharedProps } from 'fumadocs-ui/contexts/search';
import { withBasePath } from '@/lib/paths';

const searchClient = staticClient({ from: withBasePath('/api/search') });

export default function ProgramSearch(props: SharedProps) {
  const { search, setSearch, query } = useDocsSearch({ client: searchClient });
  return (
    <SearchDialog search={search} onSearchChange={setSearch} isLoading={query.isLoading} {...props}>
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput placeholder="Search lessons, API symbols, and labs…" />
          <SearchDialogClose />
        </SearchDialogHeader>
        {query.error ? (
          <p className="search-error">
            The search index could not be loaded. Please reload the page and try again.
          </p>
        ) : (
          <SearchDialogList items={query.data !== 'empty' ? query.data : null} />
        )}
        <SearchDialogFooter>
          <span>Search the Analyst Program and Rust / Python / WASM API reference</span>
        </SearchDialogFooter>
      </SearchDialogContent>
    </SearchDialog>
  );
}
