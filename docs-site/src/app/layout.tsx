import type { Metadata } from 'next';
import { Providers } from '@/components/providers';
import './globals.css';

export const metadata: Metadata = {
  title: {
    default: 'Finstack Quant · Analyst Program & API Reference',
    template: '%s · Finstack Quant',
  },
  description:
    'Learn markets, pricing, risk, and credit with the Analyst Program, or browse the unified Rust, Python, and WebAssembly API reference.',
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en" suppressHydrationWarning>
      <body>
        <a className="skip-link" href="#main-content">
          Skip to content
        </a>
        <Providers>{children}</Providers>
      </body>
    </html>
  );
}
