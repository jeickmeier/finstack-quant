import type * as PageTree from 'fumadocs-core/page-tree';

export const navigation: PageTree.Root = {
  name: 'Component registry',
  children: [
    { type: 'folder', name: 'Component registry', defaultOpen: false, children: [
      { type: 'page', name: 'Installation and MCP', url: '/docs/registry/distribution' },
      { type: 'page', name: 'Upgrading', url: '/docs/registry/upgrading' },
      { type: 'page', name: 'Theming and branding', url: '/docs/registry/theming' },
      { type: 'page', name: 'Primitives', url: '/docs/registry/primitives' },
      { type: 'page', name: 'Individual components', url: '/docs/registry/components' },
      { type: 'page', name: 'Blocks · Pricing workbench', url: '/docs/registry/workbench' },
    ] },
  ],
};
