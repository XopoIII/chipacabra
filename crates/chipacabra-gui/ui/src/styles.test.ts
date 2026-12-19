import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const css = readFileSync(resolve("src", "styles.css"), "utf8");
const appSource = readFileSync(resolve("src", "App.tsx"), "utf8");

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

describe("visual theme contract", () => {
  it("follows the system light and dark color scheme", () => {
    expect(css).toContain("color-scheme: light dark");
    expect(css).toContain("@media (prefers-color-scheme: dark)");

    const light = definedVariables(rootBlock(css));
    const dark = definedVariables(darkBlock(css));
    for (const token of [
      "--accent",
      "--text",
      "--surface",
      "--card",
      "--search-bg",
      "--border",
      "--divider",
      "--shadow",
      "--danger",
    ]) {
      expect(light.has(token), `light ${token}`).toBe(true);
      expect(dark.has(token), `dark ${token}`).toBe(true);
    }
    expect(darkBlock(css)).toContain("--surface: #202020");
    expect(darkBlock(css)).toContain("--accent: #60cdff");
  });

  it("keeps the window opaque so WebView2 keeps subpixel text antialiasing", () => {
    expect(css).toMatch(/html,\s*body\s*\{[^}]*background:\s*var\(--surface\)/s);
    expect(css).toMatch(/\.window\s*\{[^}]*background:\s*var\(--surface\)/s);
    expect(css).toMatch(/\.window\s*\{[^}]*overflow:\s*hidden/s);
    expect(css).not.toContain("backdrop-filter");
    expect(css).not.toContain("font-smoothing");
    expect(css).toContain("--surface: #f3f3f3");
    expect(css).toContain("--surface: #202020");
    expect(rootBlock(css)).toContain("font-size: 14px");
    expect(rootBlock(css)).toContain("line-height: 1.4");
  });

  it("renders one flat monolith with no inner window card or separators", () => {
    expect(css).toMatch(/\.window\s*\{[^}]*background:\s*var\(--surface\)/s);
    expect(css).not.toMatch(/\.window\s*\{[^}]*border-radius/s);
    expect(css).not.toMatch(/\.window\s*\{[^}]*border:/s);
    expect(css).not.toMatch(/\.window\s*\{[^}]*box-shadow/s);
    expect(css).not.toMatch(/\.wsl-distro\s*\{[^}]*border/s);
    expect(css).not.toMatch(/\.footer\s*\{[^}]*border-top/s);
  });

  it("uses whole-pixel, readable font sizes everywhere", () => {
    expect(css).not.toMatch(/font-size:\s*\d+\.\d+px/);
    const sizes = [...css.matchAll(/font-size:\s*(\d+)px/g)].map((match) =>
      Number(match[1]),
    );
    expect(sizes.length).toBeGreaterThan(15);
    for (const size of sizes) {
      expect(size).toBeGreaterThanOrEqual(11);
    }
  });

  it("styles every visual class rendered by the app", () => {
    const classes = new Set<string>();
    for (const match of appSource.matchAll(/class="([^"]+)"/g)) {
      for (const token of (match[1] ?? "").split(/\s+/)) {
        if (token) classes.add(token);
      }
    }
    for (const token of [
      "selected",
      "failed",
      "busy",
      "bad",
      "removing",
      "update-row",
      "status-dot",
      "activity-detail",
    ]) {
      classes.add(token);
    }
    expect(classes.size).toBeGreaterThan(35);
    for (const className of classes) {
      expect(css.includes(`.${className}`), `.${className}`).toBe(true);
    }
  });

  it("keeps inputs and adjacent buttons at the same control height", () => {
    const heightOf = (selector: string): string | undefined => {
      const start = css.indexOf(`${selector} {`);
      expect(start, selector).toBeGreaterThanOrEqual(0);
      const block = css.slice(start, css.indexOf("}", start));
      return block.match(/(?:^|\s)height:\s*([^;]+);/)?.[1]?.trim();
    };

    expect(rootBlock(css)).toContain("--control-height: 32px");
    expect(rootBlock(css)).toContain("--control-height-compact: 30px");
    expect(heightOf(".source-url")).toBe("var(--control-height)");
    expect(heightOf(".source-manual .pill")).toBe("var(--control-height)");
    expect(heightOf(".settings-actions .source-url")).toBe("var(--control-height-compact)");
    expect(heightOf(".settings-actions .pill")).toBe("var(--control-height-compact)");
    expect(heightOf(".uninstall-actions .confirm-cancel")).toBe(
      heightOf(".uninstall-actions .confirm-remove"),
    );
  });

  it("defines every CSS variable it uses", () => {
    const defined = definedVariables(rootBlock(css));
    const referenced = new Set<string>();
    for (const match of css.matchAll(/var\((--[a-z-]+)/g)) {
      const name = match[1];
      if (name !== undefined && name !== "--tile-color") referenced.add(name);
    }
    expect(referenced.size).toBeGreaterThan(10);
    for (const token of referenced) {
      expect(defined.has(token), token).toBe(true);
    }
  });

  it("includes the Start-menu pieces: search toggle, update rows, activity list, footer", () => {
    expect(css).toContain(".search-panel");
    expect(css).toContain(".search-input");
    expect(css).not.toContain(".window-close");
    expect(css).toContain(".search-toggle");
    expect(css).toMatch(/\.update-list\s*\{[^}]*flex-direction:\s*column/s);
    expect(css).toContain(".update-row.selected");
    expect(css).toContain(".tile-check");
    expect(css).toMatch(
      /\.row-main\s*\{[^}]*display:\s*grid[^}]*grid-template-columns:\s*34px minmax\(0, 1\.3fr\) minmax\(0, 1fr\) 16px minmax\(0, 1fr\)/s,
    );
    expect(css).toMatch(/\.row-main\s*\{[^}]*overflow:\s*hidden/s);
    expect(css).toMatch(
      /\.version-current,\s*\.version-new\s*\{[^}]*overflow:\s*hidden[^}]*text-overflow:\s*ellipsis/s,
    );
    expect(css).toMatch(/\.row-action\s*\{[^}]*width:\s*30px[^}]*height:\s*30px[^}]*padding:\s*5px/s);
    expect(css).toContain(".version-current-group");
    expect(css).toMatch(/\.version-current-group\s*\{[^}]*align-items:\s*flex-end/s);
    expect(css).toContain(".version-group");
    expect(css).toContain(".version-date");
    expect(css).toContain(".version-new-group");
    expect(css).toMatch(/\.version-new-group\s*\{[^}]*align-items:\s*flex-start/s);
    expect(css).toContain(".row-action");
    expect(css).toContain(".row-confirm");
    expect(css).toContain(".confirm-remove");
    expect(css).toContain(".activity-grid");
    expect(css).toMatch(/\.activity-grid\s*\{[^}]*grid-template-columns:\s*1fr;/s);
    expect(css).toMatch(/\.activity-detail\.failed\s*\{[^}]*white-space:\s*normal/s);
    expect(css).toContain(".footer");
    expect(css).toContain(".primary");
    expect(css).toContain(".notice.warning");
    expect(css).toContain(".empty");
    expect(css).toContain(".loading-bar");
    expect(css).toContain(".loading-fill");
    expect(css).toContain("@media (prefers-reduced-motion: reduce)");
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
