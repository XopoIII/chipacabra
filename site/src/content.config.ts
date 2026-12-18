import { defineCollection } from 'astro:content';
import { docsLoader, i18nLoader } from '@astrojs/starlight/loaders';
import { docsSchema, i18nSchema } from '@astrojs/starlight/schema';
import { z } from 'astro/zod';

// Starlight runs GitHub's slugger over every path segment by default. `slug` keeps the
// URL explicit where a page needs it; Starlight strips `/index` from a section page, and
// the `ru` and `zh` landing pages keep their locale id.
const generateId = ({ entry, data }: { entry: string; data: Record<string, unknown> }) => {
  if (typeof data.slug === 'string') return data.slug;
  return entry.replace(/\.(md|mdx)$/, '').replace(/\/index$/, '');
};

const schema = docsSchema({
  extend: z.object({
    slug: z.string().optional(),
  }),
});

export const collections = {
  docs: defineCollection({ loader: docsLoader({ generateId }), schema }),
  i18n: defineCollection({ loader: i18nLoader(), schema: i18nSchema() }),
};
