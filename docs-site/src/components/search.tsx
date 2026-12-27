'use client';

import { useStaticSearch } from 'fumadocs-core/search/client';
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

const searchIndexUrl = withBasePath('/api/search');

export default function ProgramSearch(props: SharedProps) {
  const { search, onSearchChange, isLoading, data, error } = useStaticSearch({
    from: searchIndexUrl,
  });
  return (
    <SearchDialog
      search={search}
      onSearchChange={onSearchChange}
      isLoading={isLoading}
      data={data}
      {...props}
    >
      <SearchDialogOverlay />
      <SearchDialogContent>
        <SearchDialogHeader>
          <SearchDialogIcon />
          <SearchDialogInput placeholder="Search notebooks and API symbols…" />
          <SearchDialogClose />
        </SearchDialogHeader>
        {error ? (
          <p className="search-error">
            The search index could not be loaded. Please reload the page and try again.
          </p>
        ) : (
          <SearchDialogList />
        )}
        <SearchDialogFooter>
          <span>Search the notebooks and the Rust / Python / WASM API reference</span>
        </SearchDialogFooter>
      </SearchDialogContent>
    </SearchDialog>
  );
}
