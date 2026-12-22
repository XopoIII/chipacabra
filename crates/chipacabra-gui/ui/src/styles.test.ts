import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve("src", "styles.css"), "utf8");
const componentFiles = [
  resolve("src", "App.tsx"),
  ...readdirSync(resolve("src", "components"))
    .filter((file) => file.endsWith(".tsx"))
    .map((file) => resolve("src", "components", file)),
];
const allTsx = componentFiles.map((file) => readFileSync(file, "utf8")).join("\n");

function rootBlock(source: string): string {
  const start = source.indexOf(":root {");
  const end = source.indexOf("}", start);
  return source.slice(start, end);
}

function darkBlock(source: string): string {
  const media = source.indexOf("@media (prefers-color-scheme: dark)");
  const start = source.indexOf("{", media);
  let depth = 0;
  for (let index = start; index < source.length; index += 1) {
    if (source[index] === "{") depth += 1;
    else if (source[index] === "}") {
      depth -= 1;
      if (depth === 0) return source.slice(start, index);
    }
  }
  return "";
}

function definedVariables(block: string): Set<string> {
  const names = new Set<string>();
  for (const match of block.matchAll(/(--[a-z-]+)\s*:/g)) {
    if (match[1] !== undefined) names.add(match[1]);
  }
  return names;
}

describe("Obsidian Minimal visual contract", () => {
  it("supports system, dark and light themes with consistent tokens", () => {
    expect(css).toContain("color-scheme: light dark");
    expect(css).toContain("@media (prefers-color-scheme: dark)");
    expect(css).toContain(':root[data-theme="dark"]');
    expect(css).toContain(':root[data-theme="light"]');

    const light = definedVariables(rootBlock(css));
    const dark = definedVariables(darkBlock(css));
    for (const token of [
      "--bg-base",
      "--bg-surface",
      "--bg-elevated",
      "--bg-recessed",
      "--text",
      "--text-secondary",
      "--border",
      "--divider",
      "--accent",
      "--fresh",
      "--warn",
      "--danger",
    ]) {
      expect(light.has(token), `light ${token}`).toBe(true);
      expect(dark.has(token), `dark ${token}`).toBe(true);
    }
  });

  it("keeps the window opaque so WebView2 keeps subpixel text antialiasing", () => {
    expect(css).toMatch(/html,\s*body\s*\{[^}]*background:\s*var\(--bg-base\)/s);
    expect(css).toMatch(/\.window\s*\{[^}]*background:\s*var\(--bg-base\)/s);
    expect(css).toMatch(/\.window\s*\{[^}]*overflow:\s*hidden/s);
    expect(css).not.toContain("backdrop-filter");
    expect(css).not.toContain("font-smoothing");
  });

  it("uses whole-pixel, readable font sizes everywhere", () => {
    expect(css).not.toMatch(/font-size:\s*\d+\.\d+px/);
    const sizes = [...css.matchAll(/font-size:\s*(\d+)px/g)].map((match) => Number(match[1]));
    expect(sizes.length).toBeGreaterThan(20);
    for (const size of sizes) {
      expect(size).toBeGreaterThanOrEqual(11);
    }
  });

  it("styles every visual class rendered by the app and its components", () => {
    const classes = new Set<string>();
    for (const match of allTsx.matchAll(/class="([^"]+)"/g)) {
      for (const token of (match[1] ?? "").split(/\s+/)) {
        if (token) classes.add(token);
      }
    }
    for (const token of [
      "window",
      "rail",
      "workspace",
      "toolbar",
      "stage",
      "inspector",
      "group-card",
      "item-row",
      "focused",
      "checked",
      "removing",
      "modal-backdrop",
      "modal-card",
      "action-bar",
    ]) {
      classes.add(token);
    }
    expect(classes.size).toBeGreaterThan(40);
    for (const className of classes) {
      expect(css.includes(`.${className}`), `.${className}`).toBe(true);
    }
  });

  it("defines every CSS variable it uses", () => {
    const defined = definedVariables(rootBlock(css));
    const referenced = new Set<string>();
    for (const match of css.matchAll(/var\((--[a-z-]+)/g)) {
      const name = match[1];
      if (name !== undefined && name !== "--tile-color") referenced.add(name);
    }
    expect(referenced.size).toBeGreaterThan(15);
    for (const token of referenced) {
      expect(defined.has(token), token).toBe(true);
    }
  });

  it("includes three-pane desktop layout, responsive slide-over inspector and reduced motion", () => {
    expect(css).toMatch(/\.window\s*\{[^}]*display:\s*grid/s);
    expect(css).toContain("@media (max-width: 840px)");
    expect(css).toContain(".inspector.open");
    expect(css).toContain("@media (prefers-reduced-motion: reduce)");
  });

  it("keeps stage and modal children from shrinking so cards scroll instead of clipping", () => {
    expect(css).toMatch(/\.stage\s*\{[^}]*overflow-y:\s*auto/s);
    expect(css).toMatch(/\.stage\s*>\s*\*\s*\{[^}]*flex-shrink:\s*0/s);
    expect(css).toMatch(/\.modal-body\s*\{[^}]*overflow-y:\s*auto/s);
    expect(css).toMatch(/\.modal-body\s*>\s*\*\s*\{[^}]*flex-shrink:\s*0/s);
  });

  it("has balanced braces", () => {
    let depth = 0;
    for (const char of css) {
      if (char === "{") depth += 1;
      else if (char === "}") depth -= 1;
      expect(depth).toBeGreaterThanOrEqual(0);
    }
    expect(depth).toBe(0);
  });
});
