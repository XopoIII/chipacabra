#!/usr/bin/env node
/**
 * Generates the Starlight content tree from the repository documents.
 *
 * The markdown in `docs/` and the top-level READMEs stay the single source of truth: the
 * site is another view of them, never a copy that can drift. Every run rebuilds
 * `site/src/content/docs` from scratch; that directory is ignored by git, so a stale page
 * cannot survive a rename.
 *
 * A link that cannot be mapped to a page route or to a repository file fails the run. That
 * is deliberate: a site build that silently drops an internal link is worse than no site.
 *
 * Usage: node scripts/build-docs-site.mjs
 */

import { existsSync } from 'node:fs';
import { mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { en } from '../site/i18n/en.mjs';
import { ru } from '../site/i18n/ru.mjs';
import { zh } from '../site/i18n/zh.mjs';
import { basePath } from '../site/site.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SITE_DIR = path.join(ROOT, 'site');
const CONTENT_DIR = path.join(SITE_DIR, 'src', 'content', 'docs');
const SIDEBAR_FILE = path.join(SITE_DIR, 'src', 'sidebar.generated.mjs');
const REPOSITORY = 'https://github.com/Xopoiii/chipacabra';
const RAW = 'https://raw.githubusercontent.com/Xopoiii/chipacabra';
const BRANCH = 'main';
const LOCALES = ['en', 'ru', 'zh'];
const LOCALE_PREFIX = { en: '', ru: 'ru', zh: 'zh' };
const README = { en: 'README.md', ru: 'README.ru.md', zh: 'README.zh.md' };
const LINK = /(!?)\[((?:[^\[\]]|\[[^\]]*\])*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;

/** Navigation and index labels; `site/i18n/<locale>.mjs` holds all three languages. */
const LABELS = { en, ru, zh };

/** Pages are collected first and written second: links need the complete route table. */
const pages = [];
const pageBySource = new Map();
let failed = false;

function fail(message) {
  failed = true;
  console.error(`build-docs-site: ${message}`);
}

function routeFor(locale, slug) {
  const prefix = LOCALE_PREFIX[locale] ? `${LOCALE_PREFIX[locale]}/` : '';
  return `/${prefix}${slug}/`.replace(/\/{2,}/g, '/');
}

function assertRelative(route) {
  if (!route.startsWith('/') || !route.endsWith('/')) {
    throw new Error(`route ${route} must start and end with a slash`);
  }
  return route;
}

/**
 * Absolute link inside the deployed site. Starlight's link validator checks an absolute
 * internal link against the built page set; a relative one is reported as unvalidated, and
 * the same page URL is not reliable as a file-relative path once a page is generated into a
 * different directory than its source.
 */
function linkTo(route, anchor = '') {
  return `${basePath}${route}${anchor}`;
}

function takeTitle(source, text) {
  const match = /^#\s+(.+?)\s*$/m.exec(text);
  if (!match) {
    fail(`${source}: there is no level-one heading to use as the page title`);
    return { title: path.basename(source, '.md'), body: text };
  }
  const body = `${text.slice(0, match.index)}${text.slice(match.index + match[0].length)}`;
  const title = match[1].replace(/<[^>]+>/g, '').replace(/&nbsp;/g, ' ').trim();
  return { title, body: body.replace(/^\n+/, '') };
}

/**
 * Drops the "English / Russian / Chinese" switch line; Starlight renders its own picker.
 * The Russian and Chinese labels are written as escapes so this file stays ASCII.
 */
function stripLanguageSwitch(body) {
  const lines = body.split('\n');
  let seen = 0;
  for (let index = 0; index < lines.length && seen < 3; index += 1) {
    if (!lines[index].trim()) continue;
    seen += 1;
    if (
      /\[(English|Russian|Chinese|\u0420\u0443\u0441\u0441\u043a\u0438\u0439|\u4e2d\u6587|\u7b80\u4f53\u4e2d\u6587)\]\(/.test(
        lines[index],
      )
    ) {
      lines.splice(index, 1);
      break;
    }
  }
  return lines.join('\n');
}

async function addDocumentPage({ source, locale, slug, title, description, route }) {
  const text = await readFile(path.join(ROOT, source), 'utf8');
  const parsed = takeTitle(source, text);
  const body = stripLanguageSwitch(parsed.body);
  const page = {
    source,
    locale,
    slug,
    route: assertRelative(route ?? routeFor(locale, slug)),
    title,
    description,
    body,
  };
  pageBySource.set(source, page);
  pages.push(page);
  return page;
}

function isFile(file) {
  return existsSync(path.join(ROOT, file));
}

/**
 * Maps one link target to the URL the site will serve. Relative `.md` links keep working
 * because every source page has a route; repository files that are not pages (LICENSE,
 * configs/apps.example.toml, SECURITY.md) link to GitHub so a reader still reaches them.
 */
function resolveLink(source, raw, image) {
  const hashIndex = raw.indexOf('#');
  const target = hashIndex === -1 ? raw : raw.slice(0, hashIndex);
  const anchor = hashIndex === -1 ? '' : raw.slice(hashIndex);

  if (!target || /^(https?:|mailto:|tel:|data:)/i.test(target)) return raw;
  if (target.startsWith('/')) {
    fail(`${source}: ${raw} is an absolute link; the site lives under /chipacabra, so write a relative one`);
    return raw;
  }

  let repoPath = path.posix.normalize(path.posix.join(path.posix.dirname(source), target));
  if (repoPath.startsWith('..')) {
    fail(`${source}: ${raw} leaves the repository`);
    return raw;
  }
  if (target.endsWith('/')) repoPath = path.posix.join(repoPath, 'README.md');

  const page = pageBySource.get(repoPath);
  if (page) return linkTo(page.route, anchor);

  if (isFile(repoPath)) {
    return image
      ? `${RAW}/${BRANCH}/${repoPath}${anchor}`
      : `${REPOSITORY}/blob/${BRANCH}/${repoPath}${anchor}`;
  }

  fail(`${source}: ${raw} points at ${repoPath}, which is neither a page nor a repository file`);
  return raw;
}

/** Rewrites markdown links outside fenced code blocks. */
function rewriteLinks(page) {
  const lines = page.body.split('\n');
  const output = [];
  let fenced = false;
  for (const line of lines) {
    if (/^\s*```/.test(line)) {
      fenced = !fenced;
      output.push(line);
      continue;
    }
    if (fenced) {
      output.push(line);
      continue;
    }
    output.push(
      line
        .replace(LINK, (whole, bang, text, target) => {
          const rewrittenText = text.replace(LINK, (_w, b, t, u) =>
            `${b}[${t}](${resolveLink(page.source, u, Boolean(b))})`,
          );
          return `${bang}[${rewrittenText}](${resolveLink(page.source, target, Boolean(bang))})`;
        })
        .replace(
          /(<(?:img|source)\b[^>]*?\b(?:src|srcset)=["'])([^"']+)(["'])/gi,
          (whole, before, target, after) => {
            const resolved = resolveLink(page.source, target.trim(), true);
            return `${before}${resolved}${after}`;
          },
        ),
    );
  }
  page.body = output.join('\n');
}

function frontmatter(fields) {
  const lines = ['---'];
  for (const [key, value] of Object.entries(fields)) {
    if (value === undefined) continue;
    lines.push(`${key}: ${JSON.stringify(String(value))}`);
  }
  lines.push('---', '');
  return lines.join('\n');
}

function outputFile(route) {
  const slug = route.slice(1, -1);
  return path.join(CONTENT_DIR, slug ? `${slug}.md` : 'index.md');
}

async function readMarkdownList(directory) {
  const absolute = path.join(ROOT, directory);
  if (!existsSync(absolute)) return [];
  const entries = await readdir(absolute, { withFileTypes: true });
  return entries
    .filter((entry) => entry.isFile() && entry.name.endsWith('.md'))
    .map((entry) => entry.name)
    .sort();
}

async function collect() {
  for (const locale of LOCALES) {
    await addDocumentPage({
      source: README[locale],
      locale,
      slug: 'overview',
      title: LABELS[locale].pages.overview,
      description: LABELS[locale].descriptions.overview,
    });
  }

  for (const name of await readMarkdownList('docs')) {
    if (name === 'README.md') continue;
    const slug = name.slice(0, -3);
    for (const locale of LOCALES) {
      const source = locale === 'en' ? `docs/${name}` : `docs/${locale}/${name}`;
      if (!isFile(source)) {
        if (locale === 'en') fail(`docs/${name} has no ${locale} page`);
        continue;
      }
      await addDocumentPage({
        source,
        locale,
        slug,
        title: LABELS[locale].pages[slug] ?? slug,
        description: LABELS[locale].descriptions[slug],
      });
    }
  }

  for (const locale of LOCALES) {
    const source = locale === 'en' ? 'docs/README.md' : `docs/${locale}/README.md`;
    await addDocumentPage({
      source,
      locale,
      slug: 'docs',
      title: LABELS[locale].pages.docs,
      description: LABELS[locale].descriptions.docs,
    });
  }
}

function addLandingCopy() {
  return [
    ['site/content/index.mdx', path.join(CONTENT_DIR, 'index.mdx')],
    ['site/content/ru/index.mdx', path.join(CONTENT_DIR, 'ru', 'index.mdx')],
    ['site/content/zh/index.mdx', path.join(CONTENT_DIR, 'zh', 'index.mdx')],
  ];
}

/** Starlight sidebar: every source page appears exactly once, in a stable reading order. */
function buildSidebar() {
  const item = (slug) => ({
    slug,
    label: LABELS.en.pages[slug],
    translations: { ru: LABELS.ru.pages[slug], zh: LABELS.zh.pages[slug] },
  });
  const group = (key, items) => ({
    label: LABELS.en.groups[key],
    translations: { ru: LABELS.ru.groups[key], zh: LABELS.zh.groups[key] },
    collapsed: false,
    items: items.map(item),
  });

  return [
    group('start', ['overview', 'docs']),
    group('guides', ['cli', 'profile', 'providers', 'gui', 'wsl']),
    group('reference', ['security', 'development', 'faq']),
  ];
}

/**
 * Keeps the published `llms.txt` on the version the crate reports.
 *
 * Assistants repeat the version they read, so a stale line is a wrong fact that spreads.
 * The manifest is the only source: this runs before every build, and CI builds the site.
 */
async function syncLlmsVersion() {
  const manifest = await readFile(path.join(ROOT, 'Cargo.toml'), 'utf8');
  const version = /^version = "([^"]+)"$/m.exec(manifest)?.[1];
  if (!version) throw new Error('Cargo.toml has no package version');
  const file = path.join(SITE_DIR, 'public', 'llms.txt');
  const text = await readFile(file, 'utf8');
  const next = text.replace(/^Version: [^\s]+(?=\.)/m, `Version: ${version}`);
  if (next !== text) await writeFile(file, next, 'utf8');
}

async function main() {
  await syncLlmsVersion();
  await collect();

  for (const page of pages) rewriteLinks(page);

  if (failed) {
    throw new Error('the content tree was not written');
  }

  await rm(CONTENT_DIR, { recursive: true, force: true });
  await mkdir(CONTENT_DIR, { recursive: true });

  for (const page of pages) {
    const fields = {
      title: page.title,
      description: page.description,
      editUrl: `${REPOSITORY}/edit/${BRANCH}/${page.source}`,
    };
    const file = outputFile(page.route);
    await mkdir(path.dirname(file), { recursive: true });
    await writeFile(file, `${frontmatter(fields)}${page.body.trim()}\n`, 'utf8');
  }

  for (const [from, to] of addLandingCopy()) {
    await mkdir(path.dirname(to), { recursive: true });
    await writeFile(to, await readFile(path.join(ROOT, from), 'utf8'), 'utf8');
  }

  const sidebar = buildSidebar();
  await writeFile(
    SIDEBAR_FILE,
    `// Generated by scripts/build-docs-site.mjs. Do not edit: run npm run build in site/.\nexport const sidebar = ${JSON.stringify(sidebar, null, 2)};\n`,
    'utf8',
  );

  const counts = LOCALES.map(
    (locale) => `${locale}: ${pages.filter((page) => page.locale === locale).length} pages`,
  ).join(', ');
  console.log(`build-docs-site: ${counts}`);
}

await main();
