'use client';

import { RootProvider } from 'fumadocs-ui/provider/next';
import RegistrySearch from './search';

export function Providers({ children }: { children: React.ReactNode }) {
  return <RootProvider search={{ SearchDialog: RegistrySearch }}>{children}</RootProvider>;
}
