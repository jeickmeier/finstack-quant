import defaultComponents from 'fumadocs-ui/mdx';
import type { MDXComponents } from 'mdx/types';
import * as notebookComponents from './notebook-components';

export function getMDXComponents(components: MDXComponents = {}): MDXComponents {
  return { ...defaultComponents, ...notebookComponents, ...components };
}
