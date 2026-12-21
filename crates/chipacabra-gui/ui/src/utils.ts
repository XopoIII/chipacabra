import type {
  LeftoverKind,
  PackageCandidate,
  SourceDialogState,
  ThemeMode,
  UpToDateView,
  UpdateView,
  WslGroup,
} from "./types";

export const CLOSED_SOURCE_DIALOG: SourceDialogState = {
  open: false,
  name: "",
  candidates: [],
  packages: [],
  selected: null,
  selectedPackage: null,
  manualUrl: "",
  asset: "",
  preview: null,
  error: null,
};

const TILE_COLORS = [
  "#61afef",
  "#98c379",
  "#c678dd",
  "#56b6c2",
  "#d19a66",
  "#e06c75",
];

const ECOSYSTEM_PROVIDERS = new Set(["npm", "nvm", "cargo", "pip", "pipx", "gem", "go"]);
const SYSTEM_PROVIDERS = new Set([
  "winget",
  "msstore",
  "scoop",
  "chocolatey",
  "brew",
  "macports",
  "appstore",
  "sparkle",
]);

export const THEME_STORAGE_KEY = "chipacabra.theme";

export function readStoredTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "dark" || saved === "light" || saved === "system") return saved;
  } catch {
    // Storage may be unavailable in restricted environments.
  }
  return "system";
}

export function applyTheme(mode: ThemeMode) {
  const root = document.documentElement;
  if (mode === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", mode);
  }
  try {
    localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Ignore storage write failures.
  }
}

export function packageKey(candidate: PackageCandidate): string {
  return `${candidate.source}:${candidate.id}`;
}

export function keyOf(update: UpdateView): string {
  const target = update.target ? `@${update.target}` : "";
  return update.wslDistro
    ? `${update.provider}:${update.wslDistro}:${update.manager ?? ""}:${update.package}${target}`
    : `${update.provider}:${update.package}${target}`;
}

export function upToDateKeyOf(app: UpToDateView): string {
  return app.key ?? `uptodate:${app.provider}:${app.source ?? app.name}`;
}

export function providerLabel(update: UpdateView): string {
  if (update.wslDistro) {
    const manager = update.manager ? ` · ${update.manager}` : "";
    const target = update.target ? ` · ${update.target}` : "";
    return `WSL ${update.wslDistro}${manager}${target}`;
  }
  return update.target ? `${update.provider} · ${update.target}` : update.provider;
}

export function providerFamilyClass(provider: string): string {
  if (provider === "wsl") return "fam-wsl";
  if (provider === "github") return "fam-github";
  if (provider === "drivers") return "fam-driver";
  if (ECOSYSTEM_PROVIDERS.has(provider)) return "fam-ecosystem";
  if (SYSTEM_PROVIDERS.has(provider)) return "fam-system";
  return "";
}

export function providerChipClass(provider: string): string {
  const family = providerFamilyClass(provider);
  return family ? `chip ${family}` : "chip";
}

export function wslManagers(group: WslGroup): string {
  const managers = new Set<string>();
  for (const update of group.updates) {
    if (update.manager) managers.add(update.manager);
  }
  return [...managers].sort().join(", ");
}

export function upToDateEntry(update: UpdateView): UpToDateView {
  const installed = update.version;
  const name =
    installed && installed !== update.available && update.name.includes(installed)
      ? update.name.replace(installed, update.available)
      : update.name;
  const packageSource =
    update.provider === "github" || ECOSYSTEM_PROVIDERS.has(update.provider)
      ? update.package
      : null;
  return {
    key: `uptodate:${update.provider}:${packageSource ?? name}`,
    name,
    publisher: update.publisher ?? null,
    version: update.available,
    provider: update.provider,
    source: packageSource,
    icon: update.icon ?? null,
    installPath: update.installPath ?? null,
    executablePath: update.executablePath ?? null,
    bundleId: update.bundleId ?? null,
    installSource: update.installSource ?? null,
  };
}

export function leftoverKindLabel(kind: LeftoverKind): string {
  switch (kind) {
    case "orphanedApp":
      return "App";
    case "brokenShortcut":
      return "Shortcut";
    case "wslResidualConfig":
      return "WSL config";
    case "wslOrphanedPackage":
      return "WSL orphan";
    case "orphanedAutostart":
      return "Autostart";
    case "orphanedData":
      return "Orphaned data";
  }
}

export function leftoverGroupTitle(kind: LeftoverKind): string {
  switch (kind) {
    case "orphanedApp":
      return "Orphaned apps";
    case "brokenShortcut":
      return "Broken shortcuts";
    case "wslResidualConfig":
      return "WSL residual configs";
    case "wslOrphanedPackage":
      return "WSL orphaned packages";
    case "orphanedAutostart":
      return "Orphaned autostart";
    case "orphanedData":
      return "Orphaned app data";
  }
}

export function compactPath(path: string): string {
  return path
    .replace(/^\/Users\/[^/]+/, "~")
    .replace(/^[A-Za-z]:\\Users\\[^\\]+/, "~");
}

export function displayVersion(version: string | null): string {
  if (!version) return "—";
  const metadata = version.search(/[+,]/);
  return metadata === -1 ? version : version.slice(0, metadata);
}

export type VersionBump = "major" | "minor" | "patch" | null;

function parseSemverParts(raw: string): [number, number, number] | null {
  const cleaned = displayVersion(raw).replace(/^v/i, "");
  const match = cleaned.match(/^(\d+)(?:\.(\d+))?(?:\.(\d+))?/);
  if (!match) return null;
  return [Number(match[1]), Number(match[2] ?? 0), Number(match[3] ?? 0)];
}

export function versionBump(current: string | null, available: string): VersionBump {
  if (!current) return null;
  const oldParts = parseSemverParts(current);
  const newParts = parseSemverParts(available);
  if (!oldParts || !newParts) return null;
  if (newParts[0] > oldParts[0]) return "major";
  if (newParts[0] === oldParts[0] && newParts[1] > oldParts[1]) return "minor";
  if (newParts[0] === oldParts[0] && newParts[1] === oldParts[1] && newParts[2] > oldParts[2]) {
    return "patch";
  }
  return null;
}

export function formatBytes(size: number): string {
  if (size < 1024) return `${size} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = size / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}

export function formatResetTime(resetAt?: number | null): string {
  return resetAt ? `, resets at ${new Date(resetAt * 1000).toLocaleTimeString()}` : "";
}

export function initials(name: string): string {
  const words = name
    .split(/[\s\-_.()[\]]+/)
    .filter((word) => /[\p{L}\p{N}]/u.test(word));
  if (words.length === 0) return "?";
  if (words.length === 1) return [...words[0]!].slice(0, 2).join("").toUpperCase();
  return words
    .slice(0, 2)
    .map((word) => [...word][0])
    .join("")
    .toUpperCase();
}

export function tileColor(name: string): string {
  let hash = 0;
  for (const char of name) {
    hash = (hash * 31 + char.codePointAt(0)!) | 0;
  }
  return TILE_COLORS[Math.abs(hash) % TILE_COLORS.length]!;
}

export function mergeBy<T>(previous: T[], incoming: T[], keyFn: (item: T) => string): T[] {
  if (incoming.length === 0) return previous;
  const incomingKeys = new Set(incoming.map(keyFn));
  return [...previous.filter((item) => !incomingKeys.has(keyFn(item))), ...incoming];
}

export function plural(count: number, singular: string, pluralForm = `${singular}s`): string {
  return `${count} ${count === 1 ? singular : pluralForm}`;
}

export function formatWarningDetail(base: string, warnings: string[]): string {
  return warnings.length > 0 ? `${base} · ${plural(warnings.length, "warning")}` : base;
}

export function formatLeftoverTooltip(
  removed: string[],
  notes: string[] | undefined,
  warnings: string[],
): string {
  const lines = [...removed, ...(notes ?? []), ...warnings];
  return lines.length > 0 ? lines.join("\n") : "Cleaned up";
}

export function formatUninstallTooltip(
  count: number,
  command: string | null,
  warnings: string[],
): string {
  const parts = [`Removed ${count} leftover(s)`];
  if (command) parts.push(command);
  parts.push(...warnings);
  return parts.join("\n");
}

export function formatInstallResultDetail(
  ok: boolean,
  error: string | null,
  blockers?: Array<{ name: string; pid: number }>,
): { detail: string; tooltip: string } {
  if (ok) return { detail: "Updated", tooltip: "Updated" };
  const list = blockers ?? [];
  const tooltip = error ?? "Update failed";
  const detail =
    list.length > 0
      ? `Blocked by ${list.map((b) => `${b.name} (pid ${b.pid})`).join(", ")}`
      : tooltip;
  return { detail, tooltip };
}

export function cliCommandForUpdate(update: UpdateView): string {
  if (update.wslDistro) {
    return `cpc update "${update.package}" --distro "${update.wslDistro}"`;
  }
  return `cpc update "${update.package}"`;
}
