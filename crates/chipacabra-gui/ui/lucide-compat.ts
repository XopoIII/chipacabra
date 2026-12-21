import { fileURLToPath, pathToFileURL } from "node:url";
import type { Plugin } from "vite";

const splitPropsModule = pathToFileURL(
  fileURLToPath(new URL("./src/solid-compat.ts", import.meta.url)),
).href;

/**
 * Rewrites lucide-solid's Solid 1 `splitProps` import to the local shim.
 *
 * Per-icon imports still come straight from lucide-solid, so unused icons are
 * tree-shaken by Vite; only the removed helper is redirected.
 */
export function lucideSolidCompat(): Plugin {
  return {
    name: "lucide-solid-compat",
    enforce: "pre",
    transform(code, id) {
      if (!id.includes("/lucide-solid/") || !code.includes("splitProps")) return null;
      const rewritten = code.replace(
        /import\s*\{([^}]*)\}\s*from\s*["']solid-js["'];?/g,
        (statement, names: string) => {
          const entries = names
            .split(",")
            .map((name) => name.trim())
            .filter(Boolean);
          if (!entries.includes("splitProps")) return statement;
          const remaining = entries.filter((name) => name !== "splitProps").join(", ");
          const keep = remaining ? `import { ${remaining} } from "solid-js";\n` : "";
          return `${keep}import { splitProps } from "${splitPropsModule}";`;
        },
      );
      return rewritten === code ? null : { code: rewritten, map: null };
    },
  };
}
