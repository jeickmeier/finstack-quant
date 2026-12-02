import { fileURLToPath } from 'node:url';
import { createMDX } from 'fumadocs-mdx/next';

const withMDX = createMDX();

/** @type {import('next').NextConfig} */
export const config = {
  output: 'export',
  // The repository root: the WASM package is linked from outside this application.
  turbopack: { root: fileURLToPath(new URL('../..', import.meta.url)) },
  basePath: process.env.NEXT_PUBLIC_BASE_PATH || '',
  trailingSlash: true,
  images: { unoptimized: true },
  reactStrictMode: true,
  // `next dev` otherwise writes AGENTS.md and CLAUDE.md into this directory.
  agentRules: false,
};

export default withMDX(config);
