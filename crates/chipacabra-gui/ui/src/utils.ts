import {
  hasTranslation,
  locale,
  plural as tPlural,
  t,
  tMessage,
  type TranslationKey,
} from "./i18n";
import type {
  Activity,
  IconColor,
  InstallProgress,
  InstallStageEvent,
  LeftoverKind,
  LocalizedText,
  PackageCandidate,
  SourceDialogState,
  TextMessage,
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
  "steam",
  "office",
  "visual-studio",
  "windows-update",
  "macos-update",
  "linux",
  "firmware",
  "flatpak-runtime",
  "drivers",
  "nvidia",
  "intel",
  "realtek",
  "hp",
]);

/** Providers whose updates belong to the operating system. */
const SYSTEM_ORIGIN_PROVIDERS = new Set([
  "linux",
  "drivers",
  "windows-update",
  "macos-update",
  "firmware",
  "flatpak-runtime",
]);

/** Localized labels for provider ids that should not be shown raw. */
const LOCALIZED_PROVIDERS = new Set([
  "windows-update",
  "macos-update",
  "linux",
  "firmware",
  "flatpak-runtime",
  "drivers",
]);

export const THEME_STORAGE_KEY = "chipacabra.theme";
export const ICON_COLOR_STORAGE_KEY = "chipacabra.iconColor";
export const NO_SOURCE_FILTER = "__no_source";

/** Matches an app or update by its display name or package identifier only. */
export function matchesNameOrPackage(
  needle: string,
  name: string,
  packageId?: string | null,
): boolean {
  if (!needle) return true;
  return (
    name.toLowerCase().includes(needle) ||
    (packageId ?? "").toLowerCase().includes(needle)
  );
}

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

export function normalizeIconColor(value: string | null | undefined): IconColor {
  if (value === "auto" || value === "mint" || value === "coral" || value === "blue") {
    return value;
  }
  return "auto";
}

export function readStoredIconColor(): IconColor {
  try {
    return normalizeIconColor(localStorage.getItem(ICON_COLOR_STORAGE_KEY));
  } catch {
    return "auto";
  }
}

export function storeIconColor(color: IconColor) {
  try {
    localStorage.setItem(ICON_COLOR_STORAGE_KEY, color);
  } catch {
    // Ignore storage write failures.
  }
}

export function isEffectiveDarkTheme(mode: ThemeMode): boolean {
  if (mode === "dark") return true;
  if (mode === "light") return false;
  try {
    return window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true;
  } catch {
    return true;
  }
}


/** Normalizes a filesystem path for conservative overlap checks. */
export function normalizeFsPath(path: string): string {
  let text = path.replace(/\\/g, "/").replace(/\/{2,}/g, "/");
  while (text.length > 1 && text.endsWith("/")) text = text.slice(0, -1);
  return text.toLowerCase();
}

/** Whether two paths are equal or one contains the other. */
export function pathOverlaps(left: string, right: string): boolean {
  if (!left || !right) return false;
  const first = normalizeFsPath(left);
  const second = normalizeFsPath(right);
  return (
    first === second ||
    first.startsWith(`${second}/`) ||
    second.startsWith(`${first}/`)
  );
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

/** Whether an update belongs to the operating-system section. */
export function isSystemUpdate(update: UpdateView): boolean {
  if (update.origin) return update.origin === "system";
  return SYSTEM_ORIGIN_PROVIDERS.has(update.provider);
}

/** Whether an update is already installed/staged and only waiting for a system restart. */
export function isPendingReboot(update: UpdateView): boolean {
  return update.source === "reboot-pending";
}

/** Whether installing an update will require a system restart afterwards. */
export function requiresRestart(update: UpdateView): boolean {
  return update.source === "reboot";
}

/** Display label for a provider id, translating known system providers. */
export function providerDisplayName(provider: string): string {
  if (LOCALIZED_PROVIDERS.has(provider)) {
    return t(`provider.${provider}` as TranslationKey);
  }
  return provider;
}

export function providerLabel(update: UpdateView): string {
  if (update.wslDistro) {
    const manager = update.manager ? ` · ${update.manager}` : "";
    const target = update.target ? ` · ${update.target}` : "";
    return `WSL ${update.wslDistro}${manager}${target}`;
  }
  const label = providerDisplayName(update.provider);
  return update.target ? `${label} · ${update.target}` : label;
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

/** Whether the webview runs on a Linux desktop. */
export function isLinuxPlatform(): boolean {
  if (typeof navigator === "undefined") {
    return false;
  }
  return /Linux/i.test(navigator.platform || navigator.userAgent || "");
}

export function leftoverKindLabel(kind: LeftoverKind): string {
  return t(`leftover.kind.${kind}` as TranslationKey);
}

export function leftoverGroupTitle(kind: LeftoverKind): string {
  return t(`leftover.group.${kind}` as TranslationKey);
}

export function leftoverRiskLabel(risk: string): string {
  if (risk === "safe" || risk === "review" || risk === "risky") {
    return t(`cleanup.risk.${risk}` as TranslationKey);
  }
  return risk;
}

export function historyActionLabel(action: string): string {
  const key = `history.action.${action}`;
  return hasTranslation(key) ? t(key as TranslationKey) : action;
}

/** Localized detail line for one activity row, including seeded history entries. */
export function activityDetail(item: Activity): string {
  if (item.history) {
    const entry = item.history;
    return `${historyActionLabel(entry.action)} · ${resolveText(entry.detailMessage, entry.detail)}`;
  }
  return resolveText(item.detail);
}

/** Localized tooltip for one activity row, including seeded history entries. */
export function activityTooltip(item: Activity): string {
  if (item.history) {
    const entry = item.history;
    const pkg = entry.package ? ` (${entry.package})` : "";
    return `${historyActionLabel(entry.action)} ${entry.name}${pkg}: ${resolveText(entry.detailMessage, entry.detail)}`;
  }
  return resolveText(item.tooltip);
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

export function formatSpeed(bytesPerSecond: number): string {
  return `${formatBytes(Math.max(0, Math.round(bytesPerSecond)))}/s`;
}

/** Whether enabling Touch ID failed because macOS denied writing sudo_local. */
export function touchIdNeedsFullDiskAccess(error: string): boolean {
  if (error.includes("full disk access required")) return true;
  return (
    error.includes("/etc/pam.d/sudo_local") &&
    /Operation not permitted|Permission denied/i.test(error)
  );
}

function stageLabel(stage: string): string {
  switch (stage) {
    case "preparing":
      return t("status.stage.preparing");
    case "downloading":
      return t("status.stage.downloading");
    case "verifying":
      return t("status.stage.verifying");
    case "installing":
      return t("status.stage.installing");
    default:
      return stage;
  }
}

/** Localized stage line shown next to the current update name. */
export function formatInstallStage(stage: InstallStageEvent | null): string {
  if (!stage) return "";
  const label = stageLabel(stage.stage);
  if (stage.detail) {
    return t("status.stageDetail", { stage: label, detail: stage.detail });
  }
  if (stage.stage !== "downloading") return label;
  if (stage.downloaded == null) return `${label}…`;
  const amount = formatBytes(stage.downloaded);
  const total = stage.totalBytes != null ? ` / ${formatBytes(stage.totalBytes)}` : "";
  if (stage.bytesPerSecond != null && stage.bytesPerSecond > 0) {
    return t("status.downloading", {
      amount,
      total,
      speed: formatSpeed(stage.bytesPerSecond),
    });
  }
  return t("status.downloadingNoSpeed", { amount, total });
}

/** Fraction (0..1) of the whole install batch represented by the current item. */
export function installProgressFraction(
  progress: InstallProgress | null,
  stage: InstallStageEvent | null,
): number {
  if (!progress || progress.total <= 0) return 0;
  let within = 0;
  if (stage && stage.key === progress.key) {
    if (
      stage.stage === "downloading" &&
      stage.downloaded != null &&
      stage.totalBytes != null &&
      stage.totalBytes > 0
    ) {
      within = Math.min(1, stage.downloaded / stage.totalBytes);
    } else if (stage.stage === "verifying") {
      within = 0.95;
    } else if (stage.stage === "installing") {
      within = 0.98;
    } else if (stage.stage === "downloading") {
      within = 0.05;
    }
  }
  return Math.min(1, Math.max(0, (progress.done + within) / progress.total));
}

/** Whether a backend error means the single UAC prompt was declined. */
export function isElevationCancelled(error: string): boolean {
  return error.replace(/^Error:\s*/, "").startsWith("elevation cancelled");
}

/** First non-empty line of a multi-line error message. */
export function firstErrorLine(error: string): string {
  const line = error.split(/\r?\n/).find((part) => part.trim() !== "");
  return (line ?? error).trim();
}

/** Formats elapsed seconds as m:ss or h:mm:ss. */
export function formatElapsed(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const minutes = Math.floor(seconds / 60);
  const remainder = seconds % 60;
  const paddedSeconds = String(remainder).padStart(2, "0");
  if (minutes >= 60) {
    const hours = Math.floor(minutes / 60);
    const paddedMinutes = String(minutes % 60).padStart(2, "0");
    return `${hours}:${paddedMinutes}:${paddedSeconds}`;
  }
  return `${minutes}:${paddedSeconds}`;
}

export function formatResetTime(resetAt?: number | null): string {
  return resetAt
    ? t("settings.resetsAt", {
        time: new Date(resetAt * 1000).toLocaleTimeString(locale()),
      })
    : "";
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
  return warnings.length > 0 ? `${base} · ${tPlural(warnings.length, "warnings.count")}` : base;
}

export function formatLeftoverTooltip(
  removed: string[],
  notes: string[] | undefined,
  warnings: string[],
): string {
  const lines = [...removed, ...(notes ?? []), ...warnings];
  return lines.length > 0 ? lines.join("\n") : t("activity.cleanedUp");
}

export function formatUninstallTooltip(
  count: number,
  command: string | null,
  warnings: string[],
): string {
  const parts = [tPlural(count, "uninstall.removedCount")];
  if (command) parts.push(command);
  parts.push(...warnings);
  return parts.join("\n");
}

export function formatInstallResultDetail(
  ok: boolean,
  error: string | null,
  blockers?: Array<{ name: string; pid: number }>,
): { detail: string; tooltip: string } {
  if (ok) {
    const updated = t("activity.updated");
    return { detail: updated, tooltip: updated };
  }
  const list = blockers ?? [];
  const tooltip = error ?? t("activity.updateFailed");
  const detail =
    list.length > 0
      ? t("activity.blockedBy", {
          names: list
            .map((blocker) =>
              t("banner.blockerPid", { name: blocker.name, pid: blocker.pid }),
            )
            .join(", "),
        })
      : tooltip;
  return { detail, tooltip };
}

/** Renders a plain string or a structured localized message. */
export function resolveText(value: LocalizedText | null | undefined, fallback = ""): string {
  if (value == null) return fallback;
  return typeof value === "string" ? value : tMessage(value, value.fallback || fallback);
}

export function progressLabel(progress: { label: string; message?: TextMessage }): string {
  return resolveText(progress.message, progress.label);
}

export function cliCommandForUpdate(update: UpdateView): string {
  if (update.wslDistro) {
    return `cpc update "${update.package}" --distro "${update.wslDistro}"`;
  }
  return `cpc update "${update.package}"`;
}
