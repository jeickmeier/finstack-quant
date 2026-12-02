import { DocsLayout } from 'fumadocs-ui/layouts/docs';
import { Brand } from '@/components/brand';
import { navigation } from '@/lib/navigation';

export default function ReaderLayout({ children }: { children: React.ReactNode }) {
  return <DocsLayout tree={navigation} nav={{ title: <Brand />, url: '/docs/registry/workbench' }} links={[]} sidebar={{ defaultOpenLevel: 0 }}>{children}</DocsLayout>;
}
