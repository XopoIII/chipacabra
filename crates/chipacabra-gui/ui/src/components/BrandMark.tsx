import { For, Show } from "solid-js";
import type { IconColor } from "../types";

/** Canonical 13x12 Ultra-Minimal Chupacabra pixel grid (mirrors `chipacabra_core::brand`). */
const GRID = [
  ".###.........",
  "..###........",
  "..#######....",
  "...########..",
  ".######EE###.",
  "#######EE####",
  "..###########",
  "...#########.",
  ".#######..F..",
  "########.....",
  "..######.....",
  "..######.....",
] as const;

const OFFSET_X = 1;
const OFFSET_Y = 2;

type CellRole = "body" | "eye" | "fang";

interface PixelCell {
  x: number;
  y: number;
  role: CellRole;
}

const CELLS: PixelCell[] = [];
for (let y = 0; y < GRID.length; y += 1) {
  const row = GRID[y];
  for (let x = 0; x < row.length; x += 1) {
    const ch = row[x];
    if (ch === "#") CELLS.push({ x: x + OFFSET_X, y: y + OFFSET_Y, role: "body" });
    else if (ch === "E") CELLS.push({ x: x + OFFSET_X, y: y + OFFSET_Y, role: "eye" });
    else if (ch === "F") CELLS.push({ x: x + OFFSET_X, y: y + OFFSET_Y, role: "fang" });
  }
}

interface Palette {
  tileBg: string;
  body: string;
  eye: string | null;
  fang: string;
}

const PALETTES: Record<IconColor, Palette> = {
  auto: { tileBg: "var(--bg-elevated)", body: "currentColor", eye: null, fang: "currentColor" },
  mint: { tileBg: "#1e222a", body: "#38d9a9", eye: "#ff6b57", fang: "#eef2f7" },
  coral: { tileBg: "#1e222a", body: "#e06c58", eye: "#56b6c2", fang: "#fafafa" },
  blue: { tileBg: "#1e222a", body: "#61afef", eye: "#e5c07b", fang: "#eef2f7" },
};

export function BrandMark(props: {
  color: IconColor;
  size?: number;
  badge?: boolean;
}) {
  const palette = () => PALETTES[props.color] ?? PALETTES.auto;
  const size = () => props.size ?? 26;

  return (
    <svg
      class="brand-svg"
      width={size()}
      height={size()}
      viewBox="0 0 16 16"
      aria-hidden="true"
    >
      <Show when={props.badge ?? true}>
        <rect x="0" y="0" width="16" height="16" rx="3.2" fill={palette().tileBg} />
      </Show>
      <g shape-rendering="crispEdges">
        <For each={CELLS}>
          {(cell) => {
            const fill = () => {
              const p = palette();
              if (cell.role === "body") return p.body;
              if (cell.role === "fang") return p.fang;
              return p.eye;
            };
            return (
              <Show when={fill() !== null}>
                <rect x={cell.x} y={cell.y} width="1" height="1" fill={fill() ?? undefined} />
              </Show>
            );
          }}
        </For>
      </g>
    </svg>
  );
}
