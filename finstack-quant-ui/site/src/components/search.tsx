'use client';

import { useDocsSearch } from 'fumadocs-core/search/client';
import { staticClient } from 'fumadocs-core/search/client/orama-static';
import { SearchDialog, SearchDialogClose, SearchDialogContent, SearchDialogFooter, SearchDialogHeader, SearchDialogIcon, SearchDialogInput, SearchDialogList, SearchDialogOverlay } from 'fumadocs-ui/components/dialog/search';
import type { SharedProps } from 'fumadocs-ui/contexts/search';

// The index is a static file, so its URL carries the deployment base path.
const index = `${process.env.NEXT_PUBLIC_BASE_PATH ?? ''}/api/search`;

export default function RegistrySearch(props: SharedProps) {
  const { search, setSearch, query } = useDocsSearch({ client: staticClient({ from: index }) });
  return <SearchDialog search={search} onSearchChange={setSearch} isLoading={query.isLoading} {...props}>
    <SearchDialogOverlay />
    <SearchDialogContent><SearchDialogHeader><SearchDialogIcon /><SearchDialogInput placeholder="Search the registry guides…" /><SearchDialogClose /></SearchDialogHeader>
      {query.error ? <p className="search-error">The search index could not be loaded. Please reload the page and try again.</p> : <SearchDialogList items={query.data !== 'empty' ? query.data : null} />}
      <SearchDialogFooter><span>Search the component registry guides</span></SearchDialogFooter>
    </SearchDialogContent>
  </SearchDialog>;
}
