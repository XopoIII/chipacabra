import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import ArrowRight from "lucide-solid/icons/arrow-right";
import Check from "lucide-solid/icons/check";
import ChevronDown from "lucide-solid/icons/chevron-down";
import ChevronRight from "lucide-solid/icons/chevron-right";
import CircleHelp from "lucide-solid/icons/circle-question-mark";
import Funnel from "lucide-solid/icons/funnel";
import Info from "lucide-solid/icons/info";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import RefreshCw from "lucide-solid/icons/refresh-cw";
import Search from "lucide-solid/icons/search";
import Settings from "lucide-solid/icons/settings";
import Star from "lucide-solid/icons/star";
import Trash from "lucide-solid/icons/trash";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import Undo2 from "lucide-solid/icons/undo-2";
import X from "lucide-solid/icons/x";

type UpdateView = {
  package: string;
  provider: string;
  name: string;
  version: string | null;
  available: string;
  currentReleased: string | null;
  availableReleased: string | null;
  releaseNotes?: string | null;
  releaseUrl?: string | null;
  icon?: string | null;
  wslDistro?: string | null;
  manager?: string | null;
  target?: string | null;
};

type UpToDateView = {
  name: string;
  version: string | null;
  provider: string;
  source?: string | null;
  icon?: string | null;
};

type LeftoverKind =
  | "orphanedApp"
  | "brokenShortcut"
  | "wslResidualConfig"
  | "wslOrphanedPackage"
  | "orphanedAutostart"
  | "orphanedData";

type LeftoverView = {
  id: string;
  kind: LeftoverKind;
  name: string;
  detail: string;
  path?: string | null;
  reason?: string | null;
  sizeBytes?: number | null;
  risk?: string | null;
};

type QuarantineEntry = {
  id: string;
  createdAt: number;
  label: string;
  items: unknown[];
};

type UndoReport = {
  id: string;
  restoredPaths: string[];
  restoredRegistryKeys: string[];
  warnings: string[];
};

type LeftoverSummary = {
  name: string;
  removed: string[];
  notes?: string[];
  warnings: string[];
  logPath?: string | null;
};

type UnmanagedView = {
  name: string;
  reason: string;
};

type SourceCandidate = {
  fullName: string;
  description?: string | null;
  stars: number;
  language?: string | null;
  pushedAt?: string | null;
  archived: boolean;
  fork: boolean;
  htmlUrl?: string | null;
};

type RepoPreview = {
  fullName: string;
  description?: string | null;
  stars: number;
  htmlUrl?: string | null;
  language?: string | null;
  pushedAt?: string | null;
  archived: boolean;
  fork: boolean;
  latestTag?: string | null;
  latestReleased?: string | null;
  compatibleAssets: string[];
  selectedAsset?: string | null;
  warning?: string | null;
};

type LearnAppResult = {
  repo: string;
  update: UpdateView | null;
  skipped?: UpdateView | null;
  upToDate?: UpToDateView | null;
  checkError?: string | null;
};

type PackageCandidate = {
  name: string;
  id: string;
  version?: string | null;
  source: string;
};

type SourceDialogState = {
  open: boolean;
  name: string;
  candidates: SourceCandidate[];
  packages: PackageCandidate[];
  selected: string | null;
  selectedPackage: string | null;
  manualUrl: string;
  asset: string;
  preview: RepoPreview | null;
  error: string | null;
};

const CLOSED_SOURCE_DIALOG: SourceDialogState = {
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

const packageKey = (candidate: PackageCandidate) => `${candidate.source}:${candidate.id}`;

type CheckView = {
  updates: UpdateView[];
  skipped?: UpdateView[];
  upToDate?: UpToDateView[];
  errors: string[];
  leftovers?: LeftoverView[];
  unmanaged?: UnmanagedView[];
  syncError?: string | null;
  checkId?: number;
  wslPending?: boolean;
};

type CheckProgress = {
  label: string;
  percent: number;
};

type WslCheckProgress = CheckProgress & {
  checkId: number;
};

type InstallProgress = {
  done: number;
  total: number;
  name: string;
  package: string;
  key: string;
};

type InstallResult = {
  package: string;
  name: string;
  key: string;
  ok: boolean;
  error: string | null;
  blockers?: BlockerView[];
};

type BlockerView = {
  name: string;
  pid: number;
};

type BlockedUpdate = {
  key: string;
  name: string;
  blockers: BlockerView[];
  closeError: string | null;
};

type WslGroup = {
  distro: string;
  updates: UpdateView[];
};

function wslManagers(group: WslGroup): string {
  const managers = new Set<string>();
  for (const update of group.updates) {
    if (update.manager) managers.add(update.manager);
  }
  return [...managers].sort().join(", ");
}

function providerLabel(update: UpdateView): string {
  return update.target ? `${update.provider} · ${update.target}` : update.provider;
}

type InstallSummary = {
  succeeded: number;
  failed: number;
  logPath: string | null;
};

type UninstallSummary = {
  key: string;
  name: string;
  command: string | null;
  removedPaths: string[];
  removedRegistryKeys: string[];
  forgottenReceipts?: string[];
  stoppedServices?: string[];
  resetPermissions?: boolean;
  keptPaths: string[];
  warnings: string[];
  logPath?: string | null;
};

type LeftoverItem = {
  id: string;
  path: string | null;
  kind: string;
  label: string;
  size: number;
  risky: boolean;
  enabled: boolean;
  requiresAdmin: boolean;
  note: string | null;
};

type UninstallPlan = {
  name: string;
  bundleId: string | null;
  bundlePath: string | null;
  method: string;
  command: string | null;
  items: LeftoverItem[];
  adminRequired: boolean;
  notes: string[];
  autoCleanup?: boolean;
};

function formatBytes(size: number): string {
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

function formatResetTime(resetAt?: number | null): string {
  return resetAt
    ? `, resets at ${new Date(resetAt * 1000).toLocaleTimeString()}`
    : "";
}

type Activity = {
  id: number;
  name: string;
  ok: boolean;
  detail: string;
  tooltip: string;
};

type HistoryEntry = {
  timestamp: number;
  action: string;
  name: string;
  package?: string | null;
  ok: boolean;
  detail: string;
};

type DoctorCheck = {
  id: string;
  label: string;
  status: string;
  detail: string;
};

type GithubStatus = {
  authenticated: boolean;
  login?: string | null;
  source?: string | null;
  rateLimit?: number | null;
  remaining?: number | null;
  resetAt?: number | null;
  error?: string | null;
};

type DeviceLogin = {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
};

type SyncInfo = {
  gistId?: string | null;
  lastSync?: {
    at: number;
    added: number;
    updated: number;
    removed: number;
    rules: number;
  } | null;
};

type GistSyncReport = {
  gistId: string;
  created: boolean;
  added: number;
  updated: number;
  removed: number;
  rules: number;
};

type Phase = "checking" | "ready" | "installing";

type Uninstalling = { key: string; name: string };

const TILE_COLORS = [
  "#3b82f6",
  "#8b5cf6",
  "#ec4899",
  "#f97316",
  "#14b8a6",
  "#22c55e",
  "#6366f1",
  "#f59e0b",
];

const keyOf = (update: UpdateView) => {
  const target = update.target ? `@${update.target}` : "";
  return update.wslDistro
    ? `${update.provider}:${update.wslDistro}:${update.manager ?? ""}:${update.package}${target}`
    : `${update.provider}:${update.package}${target}`;
};

function upToDateEntry(update: UpdateView): UpToDateView {
  const installed = update.version;
  const name =
    installed && installed !== update.available && update.name.includes(installed)
      ? update.name.replace(installed, update.available)
      : update.name;
  const packageSource =
    update.provider === "github" ||
    ["npm", "nvm", "cargo", "pip", "pipx", "gem", "go"].includes(update.provider)
      ? update.package
      : null;
  return {
    name,
    version: update.available,
    provider: update.provider,
    source: packageSource,
    icon: update.icon ?? null,
  };
}

function leftoverKindLabel(kind: LeftoverKind): string {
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

function displayVersion(version: string | null): string {
  if (!version) return "—";
  // Build metadata (`+...`) and Homebrew's cask revision fields (`,rev,arch`)
  // are not part of the human-facing version; the tooltip keeps the raw value.
  const metadata = version.search(/[+,]/);
  return metadata === -1 ? version : version.slice(0, metadata);
}

function initials(name: string): string {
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

function tileColor(name: string): string {
  let hash = 0;
  for (const char of name) {
    hash = (hash * 31 + char.codePointAt(0)!) | 0;
  }
  return TILE_COLORS[Math.abs(hash) % TILE_COLORS.length]!;
}

function Caret(props: { open: boolean }) {
  return (
    <span class="collapsible-caret">
      <Show
        when={props.open}
        fallback={<ChevronRight class="icon-svg" aria-hidden="true" />}
      >
        <ChevronDown class="icon-svg" aria-hidden="true" />
      </Show>
    </span>
  );
}

function App() {
  const [updates, setUpdates] = createSignal<UpdateView[]>([]);
  const [skipped, setSkipped] = createSignal<UpdateView[]>([]);
  const [upToDate, setUpToDate] = createSignal<UpToDateView[]>([]);
  const [skippingKey, setSkippingKey] = createSignal<string | null>(null);
  const [restoringKey, setRestoringKey] = createSignal<string | null>(null);
  const [errors, setErrors] = createSignal<string[]>([]);
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [query, setQuery] = createSignal("");
  const [searchOpen, setSearchOpen] = createSignal(false);
  const [providerFilter, setProviderFilter] = createSignal<string | null>(null);
  const [filterOpen, setFilterOpen] = createSignal(false);
  const [phase, setPhase] = createSignal<Phase>("checking");
  const [checkProgress, setCheckProgress] = createSignal<CheckProgress>({
    label: "Preparing check",
    percent: 0,
  });
  const [wslChecking, setWslChecking] = createSignal(false);
  const [wslCheckId, setWslCheckId] = createSignal<number | null>(null);
  const [wslProgress, setWslProgress] = createSignal<CheckProgress>({
    label: "Preparing WSL2 check",
    percent: 0,
  });
  const [wslStages, setWslStages] = createSignal<CheckProgress[]>([]);
  const [wslDetailsOpen, setWslDetailsOpen] = createSignal(false);
  const [wslError, setWslError] = createSignal<string | null>(null);
  const [progress, setProgress] = createSignal<InstallProgress | null>(null);
  const [activity, setActivity] = createSignal<Activity[]>([]);
  const [checkError, setCheckError] = createSignal<string | null>(null);
  const [installError, setInstallError] = createSignal<string | null>(null);
  const [uninstallError, setUninstallError] = createSignal<string | null>(null);
  const [leftoverError, setLeftoverError] = createSignal<string | null>(null);
  const [leftovers, setLeftovers] = createSignal<LeftoverView[]>([]);
  const leftoverTotal = () =>
    leftovers().reduce((total, item) => total + (item.sizeBytes ?? 0), 0);
  const [confirmLeftover, setConfirmLeftover] = createSignal<string | null>(null);
  const [cleaningLeftover, setCleaningLeftover] = createSignal<string | null>(null);
  const [logPath, setLogPath] = createSignal<string | null>(null);
  const [activityOpen, setActivityOpen] = createSignal(false);
  const [expandedDistros, setExpandedDistros] = createSignal<Set<string>>(new Set());
  const [leftoversOpen, setLeftoversOpen] = createSignal(false);
  const [skippedOpen, setSkippedOpen] = createSignal(false);
  const [upToDateOpen, setUpToDateOpen] = createSignal(false);
  const [pendingPlan, setPendingPlan] = createSignal<{ key: string; plan: UninstallPlan } | null>(
    null,
  );
  const [planLoading, setPlanLoading] = createSignal(false);
  const [planSelected, setPlanSelected] = createSignal<Set<string>>(new Set());
  const [uninstalling, setUninstalling] = createSignal<Uninstalling | null>(null);
  const [notesFor, setNotesFor] = createSignal<UpdateView | null>(null);
  const [blocked, setBlocked] = createSignal<BlockedUpdate[]>([]);
  const [unmanaged, setUnmanaged] = createSignal<UnmanagedView[]>([]);
  const [unmanagedOpen, setUnmanagedOpen] = createSignal(false);
  const [unmanagedHelp, setUnmanagedHelp] = createSignal<string | null>(null);
  const [learning, setLearning] = createSignal<string | null>(null);
  const [doctorChecks, setDoctorChecks] = createSignal<DoctorCheck[]>([]);
  const [doctorOpen, setDoctorOpen] = createSignal(false);
  const [settingsOpen, setSettingsOpen] = createSignal(false);
  const [githubStatus, setGithubStatus] = createSignal<GithubStatus | null>(null);
  const [githubError, setGithubError] = createSignal<string | null>(null);
  const [githubBusy, setGithubBusy] = createSignal(false);
  const [githubLogin, setGithubLogin] = createSignal<DeviceLogin | null>(null);
  const [githubTokenInput, setGithubTokenInput] = createSignal("");
  const [githubTokenOpen, setGithubTokenOpen] = createSignal(false);
  const [syncInfo, setSyncInfo] = createSignal<SyncInfo | null>(null);
  const [syncBusy, setSyncBusy] = createSignal(false);
  const [syncMessage, setSyncMessage] = createSignal<string | null>(null);
  const [syncConfirmDelete, setSyncConfirmDelete] = createSignal(false);
  const [gistInput, setGistInput] = createSignal("");
  const [syncError, setSyncError] = createSignal<string | null>(null);
  const [quarantine, setQuarantine] = createSignal<QuarantineEntry[]>([]);
  const [sourceDialog, setSourceDialog] = createSignal<SourceDialogState>(CLOSED_SOURCE_DIALOG);
  const [sourcePreviewLoading, setSourcePreviewLoading] = createSignal(false);
  const [sourceAdding, setSourceAdding] = createSignal(false);

  let searchInput: HTMLInputElement | undefined;
  let nextActivityId = 1;
  let activeCheck = 0;

  const busy = createMemo(
    () =>
      phase() !== "ready" ||
      uninstalling() !== null ||
      planLoading() ||
      cleaningLeftover() !== null ||
      skippingKey() !== null ||
      restoringKey() !== null,
  );

  const providers = createMemo(() => {
    const counts = new Map<string, number>();
    for (const update of updates()) {
      counts.set(update.provider, (counts.get(update.provider) ?? 0) + 1);
    }
    return [...counts.entries()].sort(([left], [right]) => left.localeCompare(right));
  });

  const filtered = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    return updates().filter((update) => {
      if (provider !== null && update.provider !== provider) return false;
      if (!needle) return true;
      return [
        update.name,
        update.package,
        update.provider,
        update.wslDistro ?? "",
        update.manager ?? "",
        update.target ?? "",
        update.available,
        update.version ?? "",
      ]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    });
  });

  const hostFiltered = createMemo(() => filtered().filter((update) => !update.wslDistro));

  const wslGroups = createMemo<WslGroup[]>(() => {
    const groups = new Map<string, UpdateView[]>();
    for (const update of filtered()) {
      const distro = update.wslDistro;
      if (!distro) continue;
      const list = groups.get(distro) ?? [];
      list.push(update);
      groups.set(distro, list);
    }
    return [...groups.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([distro, list]) => ({ distro, updates: list }));
  });

  const selectedCount = createMemo(
    () =>
      updates().filter((update) => !update.wslDistro && selected().has(keyOf(update))).length,
  );

  const allVisibleSelected = createMemo(() => {
    const visible = hostFiltered();
    return visible.length > 0 && visible.every((update) => selected().has(keyOf(update)));
  });

  const statusText = createMemo(() => {
    if (phase() === "checking") return `Checking for updates: ${checkProgress().percent}%`;
    if (phase() === "installing") {
      const current = progress();
      if (!current) return "Preparing installation…";
      return `Installing ${current.done + 1} of ${current.total} · ${current.name}`;
    }
    const removing = uninstalling();
    if (removing) return `Uninstalling ${removing.name}…`;
    if (checkError() || installError() || uninstallError() || leftoverError()) {
      return "Something went wrong";
    }
    if (
      wslChecking() &&
      updates().length === 0 &&
      skipped().length === 0 &&
      leftovers().length === 0
    ) {
      return "Checking WSL2 packages";
    }
    const count = updates().length;
    const skippedCount = skipped().length;
    const skippedSuffix = skippedCount > 0 ? ` · ${skippedCount} skipped` : "";
    if (count === 0) {
      const stale = leftovers().length;
      if (stale > 0) {
        return `${stale} leftover${stale === 1 ? "" : "s"} can be cleaned${skippedSuffix}`;
      }
      if (skippedCount > 0) {
        return `${skippedCount} skipped update${skippedCount === 1 ? "" : "s"}`;
      }
      return "Everything is up to date";
    }
    const wslCount = updates().filter((update) => update.wslDistro).length;
    const suffix = wslCount > 0 ? ` · ${wslCount} in WSL` : "";
    if (errors().length > 0) {
      return `${count} update${count === 1 ? "" : "s"} · ${errors().length} check error${errors().length === 1 ? "" : "s"}${suffix}${skippedSuffix}`;
    }
    return `${count} update${count === 1 ? "" : "s"} available${suffix}${skippedSuffix}`;
  });

  async function loadWslCheck(checkId: number, token: number) {
    setWslCheckId(checkId);
    setWslProgress({ label: "Initializing WSL2", percent: 0 });
    setWslStages([]);
    setWslError(null);
    let failed = false;
    try {
      const result = await invoke<CheckView>("check_wsl_updates", {
        profilePath: null,
        checkId,
      });
      if (token !== activeCheck) return;
      const incomingSkipped = result.skipped ?? [];
      const incomingUpToDate = result.upToDate ?? [];
      const incomingLeftovers = result.leftovers ?? [];
      const incomingUnmanaged = result.unmanaged ?? [];
      if (result.updates.length > 0) {
        const incoming = new Set(result.updates.map(keyOf));
        setUpdates((previous) => [
          ...previous.filter((item) => !incoming.has(keyOf(item))),
          ...result.updates,
        ]);
      }
      if (incomingSkipped.length > 0) {
        const incoming = new Set(incomingSkipped.map(keyOf));
        setSkipped((previous) => [
          ...previous.filter((item) => !incoming.has(keyOf(item))),
          ...incomingSkipped,
        ]);
      }
      if (incomingUpToDate.length > 0) {
        const incoming = new Set(incomingUpToDate.map((item) => item.name));
        setUpToDate((previous) => [
          ...previous.filter((item) => !incoming.has(item.name)),
          ...incomingUpToDate,
        ]);
      }
      if (incomingLeftovers.length > 0) {
        const incoming = new Set(incomingLeftovers.map((item) => item.id));
        setLeftovers((previous) => [
          ...previous.filter((item) => !incoming.has(item.id)),
          ...incomingLeftovers,
        ]);
      }
      if (incomingUnmanaged.length > 0) {
        const incoming = new Set(incomingUnmanaged.map((item) => item.name));
        setUnmanaged((previous) => [
          ...previous.filter((item) => !incoming.has(item.name)),
          ...incomingUnmanaged,
        ]);
      }
      if (result.errors.length > 0) {
        setErrors((previous) => [...previous, ...result.errors]);
      }
    } catch (error) {
      if (token !== activeCheck) return;
      failed = true;
      const message = String(error);
      setWslError(message);
      setWslProgress({ label: "WSL2 check failed", percent: 100 });
      setErrors((previous) => [...previous, `WSL2 check failed: ${message}`]);
    } finally {
      if (token === activeCheck) {
        setWslCheckId(null);
        setWslChecking(false);
        if (!failed) {
          setWslProgress({ label: "WSL2 check finished", percent: 100 });
        }
      }
    }
  }

  async function runCheck(clearActionErrors = false) {
    const token = ++activeCheck;
    if (clearActionErrors) {
      setInstallError(null);
      setUninstallError(null);
      setLeftoverError(null);
    }
    setPhase("checking");
    setCheckProgress({ label: "Preparing check", percent: 0 });
    setWslChecking(false);
    setWslCheckId(null);
    setWslProgress({ label: "Preparing WSL2 check", percent: 0 });
    setWslStages([]);
    setWslDetailsOpen(false);
    setWslError(null);
    setCheckError(null);
    setProgress(null);
    setConfirmLeftover(null);
    setNotesFor(null);
    setBlocked([]);
    closeUninstallPlan();
    try {
      const result = await invoke<CheckView>("check_updates", { profilePath: null });
      if (token !== activeCheck) return;
      setUpdates(result.updates);
      setSkipped(result.skipped ?? []);
      setUpToDate(result.upToDate ?? []);
      setErrors(result.errors);
      setLeftovers(result.leftovers ?? []);
      setUnmanaged(result.unmanaged ?? []);
      setSyncError(result.syncError ?? null);
      if (providerFilter() !== null && !result.updates.some((update) => update.provider === providerFilter())) {
        setProviderFilter(null);
      }
      const available = new Set(result.updates.map(keyOf));
      setSelected((previous) => new Set([...previous].filter((key) => available.has(key))));
      if (result.wslPending && typeof result.checkId === "number") {
        setWslChecking(true);
        void loadWslCheck(result.checkId, token);
      }
    } catch (error) {
      if (token !== activeCheck) return;
      setUpdates([]);
      setSkipped([]);
      setUpToDate([]);
      setErrors([]);
      setLeftovers([]);
      setUnmanaged([]);
      setSyncError(null);
      setWslChecking(false);
      setCheckError(String(error));
    } finally {
      if (token === activeCheck) setPhase("ready");
    }
  }

  async function cleanLeftover(item: LeftoverView) {
    setCleaningLeftover(item.id);
    setLeftoverError(null);
    try {
      const summary = await invoke<LeftoverSummary>("clean_leftover", { id: item.id });
      if (summary.logPath) setLogPath(summary.logPath);
      const detail =
        summary.warnings.length > 0
          ? `Cleaned up · ${summary.warnings.length} warning${summary.warnings.length === 1 ? "" : "s"}`
          : "Cleaned up";
      const lines = [...summary.removed, ...(summary.notes ?? []), ...summary.warnings];
      pushActivity({
        name: summary.name,
        ok: true,
        detail,
        tooltip: lines.length > 0 ? lines.join("\n") : "Cleaned up",
      });
      setLeftovers((previous) => previous.filter((entry) => entry.id !== item.id));
      void loadQuarantine();
      setConfirmLeftover(null);
    } catch (error) {
      const message = String(error);
      if (message.includes("leftover was not found")) {
        setLeftovers((previous) => previous.filter((entry) => entry.id !== item.id));
        setConfirmLeftover(null);
        pushActivity({
          name: item.name,
          ok: true,
          detail: "Already removed",
          tooltip: message,
        });
        return;
      }
      setLeftoverError(message);
      pushActivity({ name: item.name, ok: false, detail: message, tooltip: message });
    } finally {
      setCleaningLeftover(null);
    }
  }

  let installInFlight = false;
  let installSucceeded = new Set<string>();

  function removeUpdates(shouldRemove: (update: UpdateView) => boolean) {
    const remaining = updates().filter((update) => !shouldRemove(update));
    setUpdates(remaining);
    if (
      providerFilter() !== null &&
      !remaining.some((update) => update.provider === providerFilter())
    ) {
      setProviderFilter(null);
    }
  }

  async function skipUpdate(update: UpdateView) {
    const key = keyOf(update);
    setSkippingKey(key);
    try {
      await invoke("skip_update", { profilePath: null, key });
      removeUpdates((candidate) => keyOf(candidate) === key);
      setSkipped((previous) => [
        ...previous.filter((candidate) => keyOf(candidate) !== key),
        update,
      ]);
      setSelected((previous) => {
        const next = new Set(previous);
        next.delete(key);
        return next;
      });
      setNotesFor((open) => (open && keyOf(open) === key ? null : open));
      pushActivity({
        name: update.name,
        ok: true,
        detail: `Skipped ${displayVersion(update.available)}`,
        tooltip: `${update.name}: skipped ${update.available} until a different version is released`,
      });
    } catch (error) {
      const message = String(error);
      pushActivity({ name: update.name, ok: false, detail: message, tooltip: message });
    } finally {
      setSkippingKey(null);
    }
  }

  async function restoreSkipped(update: UpdateView) {
    const key = keyOf(update);
    setRestoringKey(key);
    try {
      const restored = await invoke<UpdateView>("unskip_update", {
        profilePath: null,
        key,
        version: update.available,
      });
      setSkipped((previous) =>
        previous.filter(
          (candidate) =>
            !(keyOf(candidate) === key && candidate.available === update.available),
        ),
      );
      setUpdates((previous) => [
        ...previous.filter((candidate) => keyOf(candidate) !== key),
        restored,
      ]);
      pushActivity({
        name: update.name,
        ok: true,
        detail: `Restored ${displayVersion(restored.available)}`,
        tooltip: `${update.name}: ${restored.available} will be offered again`,
      });
    } catch (error) {
      const message = String(error);
      pushActivity({ name: update.name, ok: false, detail: message, tooltip: message });
    } finally {
      setRestoringKey(null);
    }
  }

  async function loadHistory() {
    try {
      const entries = await invoke<HistoryEntry[]>("operation_history");
      if (entries.length === 0) return;
      const items: Activity[] = entries
        .slice()
        .reverse()
        .slice(0, 8)
        .map((entry) => ({
          id: nextActivityId++,
          name: entry.name,
          ok: entry.ok,
          detail: `${entry.action} · ${entry.detail}`,
          tooltip: `${entry.action} ${entry.name}${entry.package ? ` (${entry.package})` : ""}: ${entry.detail}`,
        }));
      setActivity((previous) => (previous.length > 0 ? previous : items));
    } catch {
      // History is optional; a missing cache just leaves the list empty.
    }
  }

  async function loadQuarantine() {
    try {
      setQuarantine(await invoke<QuarantineEntry[]>("quarantine_list"));
    } catch {
      // Undo is optional when the backend is unavailable.
    }
  }

  async function undoLast() {
    const entries = quarantine();
    const latest = entries[entries.length - 1];
    if (!latest || busy()) return;
    try {
      const report = await invoke<UndoReport>("undo_quarantine", { id: null });
      pushActivity({
        name: latest.label,
        ok: true,
        detail: `Restored ${report.restoredPaths.length} path(s)`,
        tooltip: [
          ...report.restoredPaths.map((path) => `restored: ${path}`),
          ...report.warnings.map((warning) => `warning: ${warning}`),
        ].join("\n") || "Restored from quarantine",
      });
      await loadQuarantine();
      await runCheck(true);
    } catch (error) {
      const message = String(error);
      pushActivity({ name: latest.label, ok: false, detail: message, tooltip: message });
    }
  }

  async function loadDoctor() {
    try {
      setDoctorChecks(await invoke<DoctorCheck[]>("doctor_checks"));
    } catch {
      // Diagnostics are optional in the GUI.
    }
  }

  function closeSourceDialog() {
    setSourceDialog((previous) => ({ ...previous, open: false }));
  }

  async function invokeGithub<T>(
    command: string,
    args?: Record<string, unknown>,
  ): Promise<T | undefined> {
    try {
      return await (args === undefined ? invoke<T>(command) : invoke<T>(command, args));
    } catch (error) {
      setGithubError(String(error));
      return undefined;
    }
  }

  function openSettings() {
    setSettingsOpen(true);
    setGithubError(null);
    void invokeGithub<GithubStatus>("github_status").then((status) => {
      if (status) setGithubStatus(status);
    });
    void invokeGithub<SyncInfo>("github_sync_info").then((info) => {
      if (info) setSyncInfo(info);
    });
  }

  async function startGithubLogin() {
    setGithubBusy(true);
    setGithubError(null);
    setGithubLogin(null);
    const login = await invokeGithub<DeviceLogin>("github_login_start");
    if (login) {
      setGithubLogin(login);
      void openGithubBrowser(login.verificationUri);
      const status = await invokeGithub<GithubStatus>("github_login_poll");
      if (status) {
        setGithubStatus(status);
        setGithubError(null);
      }
    }
    setGithubLogin(null);
    setGithubBusy(false);
  }

  async function cancelGithubLogin() {
    setGithubError(null);
    await invokeGithub("github_login_cancel");
  }

  async function openGithubBrowser(url: string) {
    await invokeGithub("github_open_browser", { url });
  }

  async function saveGithubToken() {
    setGithubBusy(true);
    setGithubError(null);
    const status = await invokeGithub<GithubStatus>("github_login_token", {
      token: githubTokenInput(),
    });
    if (status) {
      setGithubStatus(status);
      setGithubTokenInput("");
      setGithubTokenOpen(false);
    }
    setGithubBusy(false);
  }

  async function logoutGithub() {
    setGithubBusy(true);
    setGithubError(null);
    const status = await invokeGithub<GithubStatus>("github_logout");
    if (status) setGithubStatus(status);
    setGithubBusy(false);
  }

  function formatSyncReport(report: GistSyncReport): string {
    return `${report.added} added, ${report.updated} updated, ${report.removed} removed, ${report.rules} rules`;
  }

  async function syncWithGist(command: string, args: Record<string, unknown>) {
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    const report = await invokeGithub<GistSyncReport>(command, args);
    if (report) {
      setSyncInfo({
        gistId: report.gistId,
        lastSync: {
          at: Math.floor(Date.now() / 1000),
          added: report.added,
          updated: report.updated,
          removed: report.removed,
          rules: report.rules,
        },
      });
      setSyncMessage(formatSyncReport(report));
    }
    setSyncBusy(false);
  }

  async function deleteSync() {
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    const info = await invokeGithub<SyncInfo>("github_sync_delete");
    if (info) {
      setSyncInfo(info);
      setSyncMessage(null);
      setSyncConfirmDelete(false);
    }
    setSyncBusy(false);
  }

  async function disconnectSync() {
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    setSyncConfirmDelete(false);
    const info = await invokeGithub<SyncInfo>("github_sync_disconnect");
    if (info) {
      setSyncInfo(info);
      setSyncMessage(null);
    }
    setSyncBusy(false);
  }

  async function openSourceDialog(name: string) {
    if (learning() !== null) return;
    setLearning(name);
    try {
      const [githubResult, packageResult] = await Promise.allSettled([
        invoke<SourceCandidate[]>("search_sources", { name }),
        invoke<PackageCandidate[]>("search_package_sources", { name }),
      ]);
      if (githubResult.status === "rejected" && packageResult.status === "rejected") {
        throw githubResult.reason;
      }
      const candidates = githubResult.status === "fulfilled" ? (githubResult.value ?? []) : [];
      const packages = packageResult.status === "fulfilled" ? packageResult.value : [];
      const selectedPackage = packages[0] ? packageKey(packages[0]) : null;
      const selected = selectedPackage ? null : (candidates[0]?.fullName ?? null);
      setSourceDialog({
        open: true,
        name,
        candidates,
        packages,
        selected,
        selectedPackage,
        manualUrl: "",
        asset: "",
        preview: null,
        error:
          githubResult.status === "rejected" ? `GitHub search failed: ${String(githubResult.reason)}` : null,
      });
      if (selected) void previewSource(selected);
    } catch (error) {
      const message = String(error);
      pushActivity({ name, ok: false, detail: message, tooltip: message });
    } finally {
      setLearning(null);
    }
  }

  async function previewSource(repo: string) {
    const input = repo.trim();
    if (!input) {
      setSourceDialog((previous) => ({
        ...previous,
        preview: null,
        error: "Enter a GitHub repository URL or owner/repo",
      }));
      return;
    }
    setSourcePreviewLoading(true);
    setSourceDialog((previous) => ({ ...previous, error: null, preview: null }));
    try {
      const preview = await invoke<RepoPreview>("preview_source", { repo: input });
      setSourceDialog((previous) => ({
        ...previous,
        preview,
        asset: "",
        selected: preview.fullName,
        selectedPackage: null,
        error: null,
      }));
    } catch (error) {
      const message = String(error);
      setSourceDialog((previous) => ({ ...previous, preview: null, error: message }));
    } finally {
      setSourcePreviewLoading(false);
    }
  }

  function selectSourceCandidate(candidate: SourceCandidate) {
    setSourceDialog((previous) => ({
      ...previous,
      selected: candidate.fullName,
      selectedPackage: null,
      manualUrl: "",
      preview: null,
    }));
    void previewSource(candidate.fullName);
  }

  function selectPackageCandidate(candidate: PackageCandidate) {
    setSourceDialog((previous) => ({
      ...previous,
      selected: null,
      selectedPackage: packageKey(candidate),
      manualUrl: "",
      asset: "",
      preview: null,
      error: null,
    }));
  }

  async function addSource() {
    const dialog = sourceDialog();
    const selectedPackage = dialog.packages.find(
      (candidate) => packageKey(candidate) === dialog.selectedPackage,
    );
    const preview = dialog.preview;
    if (!selectedPackage && !preview) return;
    setSourceAdding(true);
    try {
      const result = selectedPackage
        ? await invoke<LearnAppResult>("learn_package_app", {
            profilePath: null,
            name: dialog.name,
            provider: selectedPackage.source,
            id: selectedPackage.id,
          })
        : await invoke<LearnAppResult>("learn_app", {
            profilePath: null,
            name: dialog.name,
            repo: preview!.fullName,
            asset: dialog.asset || null,
          });
      const sourceLabel = selectedPackage
        ? `${selectedPackage.source} ${result.repo}`
        : `GitHub ${result.repo}`;
      closeSourceDialog();
      setUnmanaged((previous) => previous.filter((item) => item.name !== dialog.name));
      setUpToDate((previous) => previous.filter((item) => item.name !== dialog.name));
      if (result.update) {
        const incoming = result.update;
        setUpdates((previous) => [
          ...previous.filter((update) => keyOf(update) !== keyOf(incoming)),
          incoming,
        ]);
      } else if (result.skipped) {
        const incoming = result.skipped;
        setSkipped((previous) => [
          ...previous.filter((update) => keyOf(update) !== keyOf(incoming)),
          incoming,
        ]);
      } else if (result.upToDate) {
        const incoming = result.upToDate;
        setUpToDate((previous) => [
          ...previous.filter((app) => app.name !== incoming.name),
          incoming,
        ]);
      }
      pushActivity({
        name: dialog.name,
        ok: true,
        detail: `Found source ${result.repo}`,
        tooltip: result.update
          ? `${dialog.name} now updates from ${sourceLabel}: ${displayVersion(result.update.version)} → ${displayVersion(result.update.available)}`
          : result.skipped
            ? `${dialog.name} now updates from ${sourceLabel}; ${result.skipped.available} is skipped`
            : `${dialog.name} now updates from ${sourceLabel}; no newer version is available`,
      });
      if (result.checkError) {
        pushActivity({
          name: dialog.name,
          ok: false,
          detail: "Source added, but the update check failed",
          tooltip: result.checkError,
        });
      }
    } catch (error) {
      const message = String(error);
      setSourceDialog((previous) => ({ ...previous, error: message }));
      pushActivity({ name: dialog.name, ok: false, detail: message, tooltip: message });
    } finally {
      setSourceAdding(false);
    }
  }

  async function closeBlockersAndRetry(entry: BlockedUpdate) {
    if (busy()) return;
    try {
      await invoke("close_blockers", { key: entry.key });
      setBlocked((previous) => previous.filter((item) => item.key !== entry.key));
      await installKeys([entry.key]);
    } catch (error) {
      const message = String(error);
      setBlocked((previous) =>
        previous.map((item) =>
          item.key === entry.key ? { ...item, closeError: message } : item,
        ),
      );
    }
  }

  async function installSelected() {
    const keys = updates()
      .filter((update) => !update.wslDistro && selected().has(keyOf(update)))
      .map(keyOf);
    await installKeys(keys);
  }

  async function installKeys(keys: string[]) {
    if (installInFlight) return;
    installInFlight = true;
    try {
      installSucceeded = new Set<string>();
      setPhase("installing");
      setInstallError(null);
      setUninstallError(null);
      setProgress(null);
      setActivity([]);
      closeUninstallPlan();
      try {
        const summary = await invoke<InstallSummary>("install_updates", {
          profilePath: null,
          keys,
        });
        if (summary.logPath) setLogPath(summary.logPath);
      } catch (error) {
        setInstallError(String(error));
      }
      setSelected(
        (previous) =>
          new Set([...previous].filter((selectedKey) => !installSucceeded.has(selectedKey))),
      );
      setPhase("ready");
      if (installSucceeded.size > 0) {
        const completed = updates().filter((update) => installSucceeded.has(keyOf(update)));
        const completedHost = completed.filter((update) => !update.wslDistro);
        if (completedHost.length > 0) {
          const incoming = completedHost.map(upToDateEntry);
          const names = new Set([
            ...completedHost.map((update) => update.name),
            ...incoming.map((entry) => entry.name),
          ]);
          setUpToDate((previous) => [
            ...previous.filter((app) => !names.has(app.name)),
            ...incoming,
          ]);
        }
        removeUpdates((update) => installSucceeded.has(keyOf(update)));
      }
    } finally {
      installInFlight = false;
    }
  }

  function closeUninstallPlan() {
    setPendingPlan(null);
    setPlanSelected(new Set<string>());
  }

  async function openUninstallPlan(update: UpdateView) {
    const key = keyOf(update);
    setPlanLoading(true);
    setPendingPlan(null);
    setPlanSelected(new Set<string>());
    setUninstallError(null);
    try {
      const result = await invoke<UninstallPlan>("plan_uninstall", { key });
      setPendingPlan({ key, plan: result });
      setPlanSelected(
        new Set(result.items.filter((item) => item.enabled).map((item) => item.id)),
      );
    } catch (error) {
      const message = String(error);
      setUninstallError(message);
      pushActivity({ name: update.name, ok: false, detail: message, tooltip: message });
    } finally {
      setPlanLoading(false);
    }
  }

  function togglePlanItem(id: string) {
    setPlanSelected((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  function toggleAllPlanItems(current: UninstallPlan) {
    const allSelected = current.items.every((item) => planSelected().has(item.id));
    setPlanSelected(
      allSelected ? new Set<string>() : new Set(current.items.map((item) => item.id)),
    );
  }

  async function confirmUninstall(current: UninstallPlan, key: string) {
    const selectedIds = current.items
      .filter((item) => planSelected().has(item.id))
      .map((item) => item.id);
    closeUninstallPlan();
    setUninstalling({ key, name: current.name });
    setUninstallError(null);
    try {
      const summary = await invoke<UninstallSummary>("uninstall_app", {
        key,
        selected: selectedIds,
      });
      if (summary.logPath) setLogPath(summary.logPath);
      const count =
        summary.removedPaths.length +
        summary.removedRegistryKeys.length +
        (summary.forgottenReceipts?.length ?? 0) +
        (summary.stoppedServices?.length ?? 0) +
        (summary.resetPermissions ? 1 : 0);
      const detail =
        summary.warnings.length > 0
          ? `Uninstalled · ${summary.warnings.length} warning${summary.warnings.length === 1 ? "" : "s"}`
          : "Uninstalled";
      pushActivity({
        name: summary.name,
        ok: true,
        detail,
        tooltip: `Removed ${count} leftover(s)${summary.command ? `\n${summary.command}` : ""}${
          summary.warnings.length > 0 ? `\n${summary.warnings.join("\n")}` : ""
        }`,
      });
      removeUpdates((update) => keyOf(update) === key);
      setSelected(
        (previous) => new Set([...previous].filter((selectedKey) => selectedKey !== key)),
      );
      void loadQuarantine();
    } catch (error) {
      const message = String(error);
      setUninstallError(message);
      pushActivity({ name: current.name, ok: false, detail: message, tooltip: message });
    } finally {
      setUninstalling(null);
    }
  }

  function pushActivity(item: Omit<Activity, "id">) {
    setActivity((previous) => [{ id: nextActivityId++, ...item }, ...previous].slice(0, 8));
  }

  function toggle(update: UpdateView) {
    if (busy()) return;
    const key = keyOf(update);
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function toggleDistro(distro: string) {
    setExpandedDistros((previous) => {
      const next = new Set(previous);
      if (next.has(distro)) next.delete(distro);
      else next.add(distro);
      return next;
    });
  }

  function toggleLeftovers() {
    setLeftoversOpen((open) => !open);
  }

  function installWslGroup(group: WslGroup) {
    const chosen = group.updates.filter((update) => selected().has(keyOf(update)));
    const keys = (chosen.length > 0 ? chosen : group.updates).map(keyOf);
    void installKeys(keys);
  }

  function toggleAllVisible() {
    const visible = hostFiltered();
    setSelected((previous) => {
      const next = new Set(previous);
      if (allVisibleSelected()) {
        for (const update of visible) next.delete(keyOf(update));
      } else {
        for (const update of visible) next.add(keyOf(update));
      }
      return next;
    });
  }

  function openSearch() {
    setSearchOpen(true);
    queueMicrotask(() => searchInput?.focus());
  }

  function closeSearch() {
    setSearchOpen(false);
    setQuery("");
  }

  function toggleSearch() {
    if (searchOpen()) closeSearch();
    else openSearch();
  }

  function onQueryKeyDown(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (query()) setQuery("");
    else closeSearch();
  }

  let disposed = false;
  const unlisteners: Array<() => void> = [];
  const track = (promise: Promise<() => void>) => {
    void promise.then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });
  };
  track(
    listen<CheckProgress>("check-progress", (event) => {
      setCheckProgress(event.payload);
    }),
  );
  track(
    listen<WslCheckProgress>("wsl-check-progress", (event) => {
      const payload = event.payload;
      if (payload.checkId !== wslCheckId()) return;
      const next = { label: payload.label, percent: payload.percent };
      setWslProgress(next);
      setWslStages((previous) => {
        const last = previous[previous.length - 1];
        if (last && last.label === next.label && last.percent === next.percent) return previous;
        return [...previous, next];
      });
    }),
  );
  track(
    listen("tray-check", () => {
      if (phase() === "ready") void runCheck();
    }),
  );
  track(
    listen<InstallProgress>("install-progress", (event) => {
      setProgress(event.payload);
    }),
  );
  track(
    listen<InstallResult>("install-result", (event) => {
      const result = event.payload;
      if (result.ok) {
        const matched = updates().find((update) => keyOf(update) === result.key);
        if (matched) installSucceeded.add(keyOf(matched));
        setBlocked((previous) => previous.filter((item) => item.key !== result.key));
      } else {
        const blockers = result.blockers ?? [];
        setBlocked((previous) => {
          const rest = previous.filter((item) => item.key !== result.key);
          if (blockers.length === 0) return rest;
          return [
            ...rest,
            { key: result.key, name: result.name, blockers, closeError: null },
          ];
        });
      }
      const blockers = result.blockers ?? [];
      const detail = result.ok
        ? "Updated"
        : blockers.length > 0
          ? `Blocked by ${blockers.map((blocker) => `${blocker.name} (pid ${blocker.pid})`).join(", ")}`
          : (result.error ?? "Update failed");
      pushActivity({
        name: result.name,
        ok: result.ok,
        detail,
        tooltip: result.ok ? "Updated" : (result.error ?? "Update failed"),
      });
    }),
  );
  onCleanup(() => {
    disposed = true;
    for (const unlisten of unlisteners) unlisten();
  });

  queueMicrotask(() => {
    void loadHistory();
    void loadDoctor();
    void loadQuarantine();
    void runCheck();
  });

  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);

  return (
    <div class={`window${isMac ? " mac" : ""}`}>
      <Show when={isMac}>
        <div class="titlebar-drag" data-tauri-drag-region />
      </Show>

      <main class="content">
        <Show when={phase() === "checking"}>
          <div class="checking">
            <div class="section-head">
              <span class="section-title">Updates</span>
              <span class="loading-percent">{checkProgress().percent}%</span>
            </div>
            <div class="loading">
              <span class="loading-label">{checkProgress().label}…</span>
              <div
                class="loading-bar"
                role="progressbar"
                aria-label="Checking progress"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={checkProgress().percent}
              >
                <span
                  class="loading-fill"
                  style={{ width: `${checkProgress().percent}%` }}
                />
              </div>
            </div>
          </div>
        </Show>

        <Show when={phase() !== "checking"}>
          <Show when={updates().length > 0}>
            <div class="section-head">
              <span class="section-title">Updates</span>
              <span class="section-count">{filtered().length}</span>
              <div class="section-actions">
                <button
                  class={`search-toggle${searchOpen() ? " active" : ""}`}
                  type="button"
                  aria-label={searchOpen() ? "Close search" : "Search"}
                  title={searchOpen() ? "Close search" : "Search"}
                  aria-expanded={searchOpen() ? "true" : "false"}
                  disabled={busy()}
                  onClick={toggleSearch}
                >
                  <Search class="icon-svg" aria-hidden="true" />
                </button>
                <div class="filter-menu">
                  <button
                    class={`filter-button${providerFilter() ? " active" : ""}`}
                    type="button"
                    aria-label="Filter by provider"
                    title={providerFilter() ? `Filter: ${providerFilter()}` : "Filter by provider"}
                    aria-expanded={filterOpen() ? "true" : "false"}
                    disabled={busy()}
                    onClick={() => {
                      setFilterOpen((open) => !open);
                    }}
                  >
                    <Funnel class="icon-svg" aria-hidden="true" />
                  </button>
                  <Show when={filterOpen()}>
                    <div class="filter-popover" role="menu">
                      <button
                        class={`filter-option${providerFilter() === null ? " active" : ""}`}
                        type="button"
                        onClick={() => {
                          setProviderFilter(null);
                          setFilterOpen(false);
                        }}
                      >
                        All
                      </button>
                      <For each={providers()}>
                        {([provider, count]) => (
                          <button
                            class={`filter-option${providerFilter() === provider ? " active" : ""}`}
                            type="button"
                            onClick={() => {
                              setProviderFilter(provider);
                              setFilterOpen(false);
                            }}
                          >
                            <span>{provider}</span>
                            <span class="filter-count">{count}</span>
                          </button>
                        )}
                      </For>
                    </div>
                  </Show>
                </div>
                <Show when={hostFiltered().length > 0}>
                  <button class="pill" type="button" disabled={busy()} onClick={toggleAllVisible}>
                    {allVisibleSelected() ? "Clear" : "Select all"}
                  </button>
                </Show>
              </div>
            </div>
            <Show when={searchOpen()}>
              <div class="search-panel">
                <div class="search-field">
                  <span class="search-icon">
                    <Search class="icon-svg" aria-hidden="true" />
                  </span>
                  <input
                    ref={searchInput}
                    class="search-input"
                    type="text"
                    placeholder="Search apps:"
                    spellcheck={false}
                    autocomplete="off"
                    value={query()}
                    onInput={(event) => setQuery(event.currentTarget.value)}
                    onKeyDown={onQueryKeyDown}
                  />
                  <Show when={query()}>
                    <button
                      class="search-clear"
                      type="button"
                      aria-label="Clear search"
                      onClick={() => {
                        setQuery("");
                        searchInput?.focus();
                      }}
                    >
                      <X class="icon-svg" aria-hidden="true" />
                    </button>
                  </Show>
                </div>
              </div>
            </Show>
            <Show when={hostFiltered().length > 0}>
            <div class="update-list">
              <For each={hostFiltered()}>
                {(update) => {
                  const key = keyOf(update);
                  const isSelected = () => selected().has(key);
                  return (
                    <div
                      class={`update-row${isSelected() ? " selected" : ""}${
                        uninstalling()?.key === key ? " removing" : ""
                      }`}
                    >
                      <button
                        class="row-main"
                        type="button"
                        aria-pressed={isSelected() ? "true" : "false"}
                        title={`${update.name} · ${providerLabel(update)}\n${update.version ?? "unknown"} → ${update.available}`}
                        onClick={() => toggle(update)}
                      >
                        <span
                          class={`tile-icon${update.icon ? " has-icon" : ""}`}
                          style={{ "--tile-color": tileColor(update.name) }}
                        >
                          <Show when={update.icon} fallback={initials(update.name)}>
                            {(icon) => <img class="app-icon" src={icon()} alt="" draggable={false} />}
                          </Show>
                          <Show when={isSelected()}>
                            <span class="tile-check">
                              <Check class="icon-svg" aria-hidden="true" />
                            </span>
                          </Show>
                        </span>
                        <span class="row-text">
                          <span class="row-name">{update.name}</span>
                          <span class="row-provider">{providerLabel(update)}</span>
                        </span>
                        <span class="version-group version-current-group">
                          <span class="version-current">{displayVersion(update.version)}</span>
                          <Show when={update.currentReleased}>
                            {(date) => <span class="version-date">{date()}</span>}
                          </Show>
                        </span>
                        <span class="version-arrow">
                          <ArrowRight class="icon-svg" aria-hidden="true" />
                        </span>
                        <span class="version-group version-new-group">
                          <span class="version-new">{displayVersion(update.available)}</span>
                          <Show when={update.availableReleased}>
                            {(date) => <span class="version-date">{date()}</span>}
                          </Show>
                        </span>
                      </button>
                      <button
                        class="row-action"
                        type="button"
                        aria-label={`Uninstall ${update.name}`}
                        title={`Uninstall ${update.name}`}
                        disabled={busy()}
                        onClick={() => void openUninstallPlan(update)}
                      >
                        <Trash class="icon-svg" aria-hidden="true" />
                      </button>
                      <button
                        class="row-action row-skip"
                        type="button"
                        aria-label={
                          skippingKey() === key
                            ? `Skipping ${update.name} ${displayVersion(update.available)}`
                            : `Skip ${update.name} ${displayVersion(update.available)}`
                        }
                        title={
                          skippingKey() === key
                            ? `Skipping ${update.name}…`
                            : `Skip this version of ${update.name}`
                        }
                        aria-busy={skippingKey() === key ? "true" : "false"}
                        disabled={busy()}
                        onClick={() => void skipUpdate(update)}
                      >
                        <Show
                          when={skippingKey() === key}
                          fallback="Skip"
                        >
                          <span class="spinner" aria-hidden="true">
                            <LoaderCircle class="icon-svg" />
                          </span>
                        </Show>
                      </button>
                      <Show when={update.releaseNotes || update.releaseUrl}>
                        <button
                          class="row-action row-notes"
                          type="button"
                          aria-label={`Release notes for ${update.name}`}
                          title={`What's new in ${update.name} ${displayVersion(update.available)}`}
                          onClick={() => setNotesFor(update)}
                        >
                          <Info class="icon-svg" aria-hidden="true" />
                        </button>
                      </Show>
                    </div>
                  );
                }}
              </For>
            </div>
            </Show>
            <Show when={wslGroups().length > 0}>
              <div class="collapsible-section">
                <For each={wslGroups()}>
                  {(group) => {
                    const expanded = () => expandedDistros().has(group.distro);
                    const selectedInGroup = () =>
                      group.updates.filter((update) => selected().has(keyOf(update))).length;
                    return (
                      <div class="wsl-distro collapsible-item">
                        <div class="collapsible-head">
                          <button
                            class="wsl-toggle collapsible-toggle"
                            type="button"
                            aria-expanded={expanded() ? "true" : "false"}
                            onClick={() => toggleDistro(group.distro)}
                          >
                            <Caret open={expanded()} />
                            <span class="collapsible-badge">WSL</span>
                            <span class="wsl-name collapsible-name">{group.distro}</span>
                            <span class="collapsible-meta">{wslManagers(group)}</span>
                            <span class="collapsible-count">{group.updates.length}</span>
                          </button>
                          <button
                            class="wsl-update"
                            type="button"
                            disabled={busy()}
                            onClick={() => installWslGroup(group)}
                          >
                            {selectedInGroup() > 0
                              ? `Update ${selectedInGroup()} in ${group.distro}`
                              : `Update all in ${group.distro}`}
                          </button>
                        </div>
                        <Show when={expanded()}>
                          <div class="update-list wsl-list collapsible-body">
                            <For each={group.updates}>
                              {(update) => {
                                const key = keyOf(update);
                                const isSelected = () => selected().has(key);
                                return (
                                  <div
                                    class={`update-row wsl-row${
                                      isSelected() ? " selected" : ""
                                    }`}
                                  >
                                    <button
                                      class="row-main"
                                      type="button"
                                      aria-pressed={isSelected() ? "true" : "false"}
                                      disabled={update.manager === "pacman"}
                                      title={`${update.name} · WSL ${group.distro}\n${update.version ?? "unknown"} → ${update.available}`}
                                      onClick={() => toggle(update)}
                                    >
                                      <span
                                        class="tile-icon"
                                        style={{ "--tile-color": tileColor(update.name) }}
                                      >
                                        {initials(update.name)}
                                        <Show when={isSelected()}>
                                          <span class="tile-check">
                                            <Check class="icon-svg" aria-hidden="true" />
                                          </span>
                                        </Show>
                                      </span>
                                      <span class="row-text">
                                        <span class="row-name">{update.name}</span>
                                        <span class="row-provider">
                                          WSL · {update.manager}
                                          {update.target ? ` · ${update.target}` : ""}
                                        </span>
                                      </span>
                                      <span class="version-group version-current-group">
                                        <span class="version-current">
                                          {displayVersion(update.version)}
                                        </span>
                                        <Show when={update.currentReleased}>
                                          {(date) => (
                                            <span class="version-date">{date()}</span>
                                          )}
                                        </Show>
                                      </span>
                                      <span class="version-arrow">
                          <ArrowRight class="icon-svg" aria-hidden="true" />
                        </span>
                                      <span class="version-group version-new-group">
                                        <span class="version-new">
                                          {displayVersion(update.available)}
                                        </span>
                                        <Show when={update.availableReleased}>
                                          {(date) => (
                                            <span class="version-date">{date()}</span>
                                          )}
                                        </Show>
                                      </span>
                                    </button>
                                    <button
                                      class="row-action"
                                      type="button"
                                      aria-label={`Uninstall ${update.name}`}
                                      title={`Uninstall ${update.name}`}
                                      disabled={busy()}
                                      onClick={() => void openUninstallPlan(update)}
                                    >
                                      <Trash class="icon-svg" aria-hidden="true" />
                                    </button>
                                  </div>
                                );
                              }}
                            </For>
                          </div>
                        </Show>
                      </div>
                    );
                  }}
                </For>
              </div>
            </Show>
          </Show>

          <Show when={upToDate().length > 0}>
            <div class="collapsible-section up-to-date-section">
              <div class="collapsible-item">
                <div class="collapsible-head">
                  <button
                    class="up-to-date-toggle collapsible-toggle"
                    type="button"
                    aria-expanded={upToDateOpen() ? "true" : "false"}
                    onClick={() => setUpToDateOpen((open) => !open)}
                  >
                    <Caret open={upToDateOpen()} />
                    <span class="collapsible-name">Up to date</span>
                    <span class="collapsible-count">{upToDate().length}</span>
                  </button>
                </div>
                <Show when={upToDateOpen()}>
                  <div class="up-to-date-list collapsible-body">
                    <For each={upToDate()}>
                      {(app) => (
                        <div class="update-row up-to-date-row">
                          <span class="row-main up-to-date-main">
                            <span
                              class={`tile-icon${app.icon ? " has-icon" : ""}`}
                              style={{ "--tile-color": tileColor(app.name) }}
                            >
                              <Show when={app.icon} fallback={initials(app.name)}>
                                {(icon) => (
                                  <img class="app-icon" src={icon()} alt="" draggable={false} />
                                )}
                              </Show>
                            </span>
                            <span class="row-text">
                              <span class="row-name">{app.name}</span>
                              <span class="row-provider">
                                {app.source ? `${app.provider} · ${app.source}` : app.provider}
                              </span>
                            </span>
                            <span class="up-to-date-version">
                              {displayVersion(app.version)}
                            </span>
                          </span>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
              </div>
            </div>
          </Show>

          <Show when={skipped().length > 0}>
            <div class="collapsible-section skipped-section">
              <div class="collapsible-item">
                <div class="collapsible-head">
                  <button
                    class="skipped-toggle collapsible-toggle"
                    type="button"
                    aria-expanded={skippedOpen() ? "true" : "false"}
                    onClick={() => setSkippedOpen((open) => !open)}
                  >
                    <Caret open={skippedOpen()} />
                    <span class="collapsible-name">Skipped</span>
                    <span class="collapsible-count">{skipped().length}</span>
                  </button>
                </div>
                <Show when={skippedOpen()}>
                  <div class="skipped-list collapsible-body">
                    <For each={skipped()}>
                      {(update) => {
                        const key = keyOf(update);
                        const restoring = () => restoringKey() === key;
                        return (
                          <div class="update-row skipped-row">
                            <span class="row-main skipped-main">
                              <span
                                class={`tile-icon${update.icon ? " has-icon" : ""}`}
                                style={{ "--tile-color": tileColor(update.name) }}
                              >
                                <Show when={update.icon} fallback={initials(update.name)}>
                                  {(icon) => (
                                    <img
                                      class="app-icon"
                                      src={icon()}
                                      alt=""
                                      draggable={false}
                                    />
                                  )}
                                </Show>
                              </span>
                              <span class="row-text">
                                <span class="row-name">{update.name}</span>
                                <span class="row-provider">{providerLabel(update)}</span>
                              </span>
                              <span
                                class="skipped-version"
                                title={`${displayVersion(update.version)} → ${displayVersion(update.available)}`}
                              >
                                <span>{displayVersion(update.version)}</span>
                                <ArrowRight
                                  class="skipped-arrow icon-svg"
                                  aria-hidden="true"
                                />
                                <span>{displayVersion(update.available)}</span>
                              </span>
                            </span>
                            <button
                              class="pill skipped-restore"
                              type="button"
                              disabled={busy()}
                              aria-busy={restoring() ? "true" : "false"}
                              aria-label={`Restore ${update.name} ${displayVersion(update.available)}`}
                              title={`Restore ${update.name} ${displayVersion(update.available)}`}
                              onClick={() => void restoreSkipped(update)}
                            >
                              <Show
                                when={restoring()}
                                fallback="Restore"
                              >
                                <span class="spinner" aria-hidden="true">
                            <LoaderCircle class="icon-svg" />
                          </span>
                                Restoring…
                              </Show>
                            </button>
                          </div>
                        );
                      }}
                    </For>
                  </div>
                </Show>
              </div>
            </div>
          </Show>

          <Show when={leftovers().length > 0}>
            <div class="collapsible-section">
              <div class="collapsible-item">
                <div class="collapsible-head">
                  <button
                    class="leftover-toggle collapsible-toggle"
                    type="button"
                    aria-expanded={leftoversOpen() ? "true" : "false"}
                    onClick={toggleLeftovers}
                  >
                    <Caret open={leftoversOpen()} />
                    <span class="collapsible-name">Leftovers</span>
                    <span class="collapsible-count">{leftovers().length}</span>
                    <Show when={leftoverTotal() > 0}>
                      <span class="leftover-total">
                        Free {formatBytes(leftoverTotal())}
                      </span>
                    </Show>
                  </button>
                </div>
                <Show when={leftoversOpen()}>
                  <div class="leftover-list collapsible-body">
              <For each={leftovers()}>
                {(item) => (
                  <div class="update-row leftover-row">
                    <span class="row-main leftover-main">
                      <span
                        class="tile-icon"
                        style={{ "--tile-color": tileColor(item.name) }}
                      >
                        {initials(item.name)}
                      </span>
                      <span class="leftover-text">
                        <span class="leftover-head-line">
                          <span class="leftover-kind">
                            {leftoverKindLabel(item.kind)}
                          </span>
                          <span class="leftover-name">{item.name}</span>
                          <Show when={item.sizeBytes}>
                            {(size) => (
                              <span class="leftover-size">{formatBytes(size())}</span>
                            )}
                          </Show>
                          <Show when={item.risk && item.risk !== "safe"}>
                            <span class="leftover-risk">{item.risk}</span>
                          </Show>
                        </span>
                        <span
                          class="leftover-detail"
                          title={item.reason ? `${item.detail}\n${item.reason}` : item.detail}
                        >
                          {item.reason ? `${item.detail} — ${item.reason}` : item.detail}
                        </span>
                      </span>
                    </span>
                    <Show
                      when={confirmLeftover() === item.id}
                      fallback={
                        <button
                          class="row-action"
                          type="button"
                          aria-label={`Delete leftover ${item.name}`}
                          title={`Delete leftover ${item.name}`}
                          disabled={busy()}
                          onClick={() => setConfirmLeftover(item.id)}
                        >
                          <Trash class="icon-svg" aria-hidden="true" />
                        </button>
                      }
                    >
                      <span class="row-confirm">
                        <button
                          class="confirm-remove"
                          type="button"
                          disabled={busy()}
                          onClick={() => void cleanLeftover(item)}
                        >
                          Delete
                        </button>
                        <button
                          class="confirm-cancel"
                          type="button"
                          disabled={busy()}
                          onClick={() => setConfirmLeftover(null)}
                        >
                          <X class="icon-svg" aria-hidden="true" />
                        </button>
                      </span>
                    </Show>
                  </div>
                )}
              </For>
                  </div>
                </Show>
              </div>
            </div>
          </Show>

          <Show
            when={
              phase() === "ready" &&
              updates().length === 0 &&
              skipped().length === 0 &&
              upToDate().length === 0 &&
              leftovers().length === 0 &&
              !wslChecking() &&
              !checkError()
            }
          >
            <div class="empty">
              <span class="empty-icon">
                <Check class="icon-svg" aria-hidden="true" />
              </span>
              <span class="empty-title">You're up to date</span>
              <span class="empty-text">No updates were found for your installed apps.</span>
            </div>
          </Show>

          <Show when={updates().length > 0 && filtered().length === 0 && !checkError()}>
            <div class="empty">
              <span class="empty-title">No matches</span>
              <span class="empty-text">Nothing matches “{query().trim()}”.</span>
            </div>
          </Show>

          <Show when={activity().length > 0}>
            <div class="collapsible-section">
              <div class="collapsible-item">
                <div class="collapsible-head">
                  <button
                    class="activity-toggle collapsible-toggle"
                    type="button"
                    aria-expanded={activityOpen() ? "true" : "false"}
                    onClick={() => setActivityOpen((open) => !open)}
                  >
                    <Caret open={activityOpen()} />
                    <span class="collapsible-name">Activity</span>
                    <span class="collapsible-count">{activity().length}</span>
                  </button>
                </div>
                <div class="activity-grid collapsible-body" hidden={!activityOpen()}>
                  <For each={activity()}>
                    {(item) => (
                      <div class="activity-item" title={item.tooltip}>
                        <span
                          class="activity-icon"
                          style={{ "--tile-color": tileColor(item.name) }}
                        >
                          {initials(item.name)}
                        </span>
                        <span class="activity-text">
                          <span class="activity-name">{item.name}</span>
                          <span class={item.ok ? "activity-detail" : "activity-detail failed"}>
                            {item.detail}
                          </span>
                        </span>
                      </div>
                    )}
                  </For>
                </div>
              </div>
            </div>
          </Show>

          <Show when={unmanaged().length > 0}>
            <div class="collapsible-section unmanaged-section">
              <div class="collapsible-item">
                <div class="collapsible-head">
                  <button
                    class="unmanaged-toggle collapsible-toggle"
                    type="button"
                    aria-expanded={unmanagedOpen() ? "true" : "false"}
                    onClick={() => setUnmanagedOpen((open) => !open)}
                  >
                    <Caret open={unmanagedOpen()} />
                    <span class="collapsible-name">No update source</span>
                    <span class="collapsible-count">{unmanaged().length}</span>
                  </button>
                </div>
                <Show when={unmanagedOpen()}>
                  <div class="unmanaged-list collapsible-body">
                    <For each={unmanaged()}>
                      {(item) => (
                        <div class="unmanaged-row">
                          <span class="unmanaged-main">
                            <span class="unmanaged-name">{item.name}</span>
                            <Show when={unmanagedHelp() === item.name}>
                              <span class="unmanaged-reason">{item.reason}</span>
                            </Show>
                          </span>
                          <button
                            class="unmanaged-help"
                            type="button"
                            aria-label={`Why ${item.name} has no update source`}
                            title={item.reason}
                            onClick={() =>
                              setUnmanagedHelp((previous) =>
                                previous === item.name ? null : item.name,
                              )
                            }
                          >
                            <CircleHelp class="icon-svg" aria-hidden="true" />
                          </button>
                          <button
                            class="pill"
                            type="button"
                            disabled={learning() !== null || busy()}
                            title={`Search for an update source for ${item.name}`}
                            onClick={() => void openSourceDialog(item.name)}
                          >
                            {learning() === item.name ? "Searching…" : "Find source"}
                          </button>
                        </div>
                      )}
                    </For>
                  </div>
                </Show>
              </div>
            </div>
          </Show>

          <Show when={blocked().length > 0}>
            <div class="notice warning">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">A running app is blocking an update</span>
                <For each={blocked()}>
                  {(entry) => (
                    <span class="blocker-row">
                      <span class="notice-text">
                        {entry.name}:{" "}
                        {entry.blockers
                          .map((blocker) => `${blocker.name} (pid ${blocker.pid})`)
                          .join(", ")}
                        {entry.closeError ? ` — ${entry.closeError}` : ""}
                      </span>
                      <button
                        class="pill"
                        type="button"
                        disabled={busy()}
                        onClick={() => void closeBlockersAndRetry(entry)}
                      >
                        Close &amp; retry
                      </button>
                    </span>
                  )}
                </For>
              </span>
            </div>
          </Show>

          <Show when={checkError()}>
            {(message) => (
              <div class="notice error">
                <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
                <span class="notice-body">
                  <span class="notice-title">Could not check for updates</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={installError()}>
            {(message) => (
              <div class="notice error">
                <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
                <span class="notice-body">
                  <span class="notice-title">Could not install updates</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={uninstallError()}>
            {(message) => (
              <div class="notice error">
                <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
                <span class="notice-body">
                  <span class="notice-title">Could not uninstall application</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={leftoverError()}>
            {(message) => (
              <div class="notice error">
                <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
                <span class="notice-body">
                  <span class="notice-title">Could not clean leftover</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={errors().length > 0}>
            <details class="notice warning">
              <summary>
                <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
                <span class="notice-title">
                  {errors().length === 1
                    ? "One provider reported an error"
                    : `${errors().length} providers reported errors`}
                </span>
                <span class="notice-chevron">›</span>
              </summary>
              <ul class="notice-list">
                <For each={errors()}>{(error) => <li>{error}</li>}</For>
              </ul>
            </details>
          </Show>
          <Show when={syncError()}>
            <div class="notice warning">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">Profile sync failed</span>
                <span class="notice-text">{syncError()}</span>
              </span>
            </div>
          </Show>
        </Show>
      </main>

      <footer class="footer">
        <span
          class="status"
          title={logPath() ? `${statusText()}\nLog: ${logPath()}` : statusText()}
        >
          <span
            class={`status-dot${busy() ? " busy" : ""}${
              checkError() || installError() || uninstallError() ? " bad" : ""
            }`}
          />
          <Show when={phase() === "installing" || uninstalling() !== null}>
            <span class="status-spinner" aria-hidden="true">
              <LoaderCircle class="icon-svg" />
            </span>
          </Show>
          <span class="status-text" title={statusText()}>
            {statusText()}
          </span>
        </span>
        <Show when={wslChecking()}>
          <button
            class="footer-loader"
            type="button"
            aria-label={`WSL2 check progress: ${wslProgress().percent}%`}
            title={`${wslProgress().label} (${wslProgress().percent}%) - click for details`}
            aria-haspopup="dialog"
            aria-expanded={wslDetailsOpen() ? "true" : "false"}
            onClick={() => setWslDetailsOpen(true)}
          >
            <LoaderCircle class="icon-svg" aria-hidden="true" />
          </button>
        </Show>
        <Show when={quarantine().length > 0}>
          <button
            class="ghost-button undo-button"
            type="button"
            aria-label="Undo last cleanup"
            title={`Undo: restore ${quarantine()[quarantine().length - 1]?.label ?? "last cleanup"}`}
            disabled={busy()}
            onClick={() => void undoLast()}
          >
            <Undo2 class="icon-svg" aria-hidden="true" />
            Undo
          </button>
        </Show>
        <Show when={doctorChecks().length > 0}>
          <button
            class={`ghost-button doctor-badge${
              doctorChecks().some((check) => check.status === "fail")
                ? " bad"
                : doctorChecks().some((check) => check.status === "warn")
                  ? " warn"
                  : ""
            }`}
            type="button"
            aria-haspopup="dialog"
            aria-expanded={doctorOpen() ? "true" : "false"}
            title={doctorChecks()
              .map((check) => `${check.status.toUpperCase()}: ${check.label}: ${check.detail}`)
              .join("\n")}
            aria-label="Environment diagnostics"
            onClick={() => setDoctorOpen(true)}
          >
            {doctorChecks().some((check) => check.status === "fail") ? (
              <TriangleAlert class="icon-svg" aria-hidden="true" />
            ) : doctorChecks().some((check) => check.status === "warn") ? (
              <CircleHelp class="icon-svg" aria-hidden="true" />
            ) : (
              <Check class="icon-svg" aria-hidden="true" />
            )}
          </button>
        </Show>
        <button
          class="ghost-button"
          type="button"
          aria-label="Refresh updates"
          title="Refresh updates"
          disabled={busy()}
          onClick={() => void runCheck(true)}
        >
          <RefreshCw class="icon-svg" aria-hidden="true" />
        </button>
        <button
          class="ghost-button settings-button"
          type="button"
          aria-label="Settings"
          title="Settings"
          onClick={openSettings}
        >
          <Settings class="icon-svg" aria-hidden="true" />
        </button>
        <button
          class="primary"
          type="button"
          disabled={busy() || selectedCount() === 0}
          onClick={() => void installSelected()}
        >
          {phase() === "installing"
            ? "Installing…"
            : `Update${selectedCount() > 0 ? ` ${selectedCount()}` : ""}`}
        </button>
      </footer>

      <Show when={wslDetailsOpen()}>
        <div
          class="uninstall-overlay"
          role="dialog"
          aria-modal="true"
          aria-label="WSL2 check progress"
          onClick={(event) => {
            if (event.target === event.currentTarget) setWslDetailsOpen(false);
          }}
        >
          <div class="uninstall-dialog wsl-progress-dialog">
            <div class="uninstall-head">
              <div class="uninstall-title">
                {wslChecking()
                  ? "Checking WSL2 packages"
                  : wslError()
                    ? "WSL2 check failed"
                    : "WSL2 check finished"}
              </div>
              <div class="uninstall-subtitle">
                Background progress for packages installed inside WSL2 distributions
              </div>
            </div>
            <div class="uninstall-body wsl-progress-body">
              <div class="wsl-progress-head">
                <span class="wsl-progress-label">{wslProgress().label}</span>
                <span class="wsl-progress-percent">{wslProgress().percent}%</span>
              </div>
              <div
                class="loading-bar"
                role="progressbar"
                aria-label="WSL2 check progress"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={wslProgress().percent}
              >
                <span
                  class="loading-fill"
                  style={{ width: `${wslProgress().percent}%` }}
                />
              </div>
              <Show when={wslError()}>
                {(message) => (
                  <div class="notice error">
                    <span class="notice-icon">
                      <TriangleAlert class="icon-svg" aria-hidden="true" />
                    </span>
                    <span class="notice-body">
                      <span class="notice-title">WSL2 check failed</span>
                      <span class="notice-text">{message()}</span>
                    </span>
                  </div>
                )}
              </Show>
              <div class="wsl-progress-stages">
                <For each={wslStages()}>
                  {(stage, index) => (
                    <div
                      class={`wsl-progress-stage${
                        wslChecking() && index() === wslStages().length - 1 ? " active" : ""
                      }`}
                    >
                      <span class="wsl-progress-stage-label">{stage.label}</span>
                      <span class="wsl-progress-stage-percent">{stage.percent}%</span>
                    </div>
                  )}
                </For>
              </div>
            </div>
            <div class="uninstall-actions">
              <button
                class="confirm-cancel"
                type="button"
                onClick={() => setWslDetailsOpen(false)}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      </Show>

      <Show when={settingsOpen()}>
        <div
          class="uninstall-overlay"
          role="dialog"
          aria-modal="true"
          aria-label="Settings"
          onClick={(event) => {
            if (event.target === event.currentTarget) setSettingsOpen(false);
          }}
        >
          <div class="uninstall-dialog settings-dialog">
            <div class="uninstall-head">
              <div class="uninstall-title">Settings</div>
              <div class="uninstall-subtitle">Local preferences for this machine</div>
            </div>
            <div class="uninstall-body settings-body">
              <section class="settings-section">
                <div class="settings-section-title">GitHub</div>
                <Show
                  when={githubStatus()}
                  fallback={
                    <p class="settings-line muted">
                      {githubError() ?? "Loading GitHub status…"}
                    </p>
                  }
                >
                  {(status) => (
                    <div class="github-status">
                      <Show
                        when={status().authenticated}
                        fallback={
                          <p class="settings-line">
                            {status().error
                              ? `Token could not be used: ${status().error}`
                              : "Not signed in to GitHub."}
                          </p>
                        }
                      >
                        <p class="settings-line">
                          Signed in as <strong>@{status().login}</strong> (
                          {status().source ?? "token"})
                        </p>
                        <Show when={status().remaining != null && status().rateLimit != null}>
                          <p class="settings-line muted">
                            GitHub API: {status().remaining}/{status().rateLimit} requests left
                            {formatResetTime(status().resetAt)}
                          </p>
                        </Show>
                      </Show>
                    </div>
                  )}
                </Show>
                <Show when={githubError()}>
                  <ul class="source-error settings-error-list">
                    <For each={(githubError() as string).split("\n").filter((line) => line.trim() !== "")}>
                      {(line) => <li>{line}</li>}
                    </For>
                  </ul>
                </Show>
                <Show when={githubLogin()}>
                  {(login) => (
                    <div class="github-login">
                      <p class="settings-line">
                        Enter code <strong class="github-code">{login().userCode}</strong> on
                        GitHub
                      </p>
                      <div class="settings-actions">
                        <button
                          class="pill"
                          type="button"
                          onClick={() => void openGithubBrowser(login().verificationUri)}
                        >
                          Open GitHub
                        </button>
                        <span class="settings-url">{login().verificationUri}</span>
                      </div>
                    </div>
                  )}
                </Show>
                <div class="settings-actions">
                  <button
                    class="pill"
                    type="button"
                    disabled={githubBusy()}
                    onClick={() => void startGithubLogin()}
                  >
                    {githubBusy() ? "Waiting…" : "Sign in with GitHub"}
                  </button>
                  <button
                    class="pill"
                    type="button"
                    disabled={githubBusy()}
                    onClick={() => setGithubTokenOpen((open) => !open)}
                  >
                    Use personal access token
                  </button>
                  <Show when={githubStatus()?.authenticated}>
                    <button
                      class="pill"
                      type="button"
                      disabled={githubBusy()}
                      onClick={() => void logoutGithub()}
                    >
                      Sign out
                    </button>
                  </Show>
                  <Show when={githubLogin() && githubBusy()}>
                    <button
                      class="pill"
                      type="button"
                      onClick={() => void cancelGithubLogin()}
                    >
                      Cancel login
                    </button>
                  </Show>
                </div>
                <Show when={githubTokenOpen()}>
                  <div class="settings-actions">
                    <input
                      class="source-url"
                      type="password"
                      placeholder="GitHub personal access token"
                      value={githubTokenInput()}
                      onInput={(event) => setGithubTokenInput(event.currentTarget.value)}
                    />
                    <button
                      class="pill"
                      type="button"
                      disabled={githubBusy() || githubTokenInput().trim() === ""}
                      onClick={() => void saveGithubToken()}
                    >
                      Save token
                    </button>
                  </div>
                </Show>
                <p class="settings-hint">
                  Tokens are stored in the system keychain and never sync with your profile.
                  Classic tokens need the `gist` scope for sync; fine-grained tokens need
                  Gists access. Public repository reads work with either.
                </p>
              </section>
              <section class="settings-section">
                <div class="settings-section-title">Sync across machines</div>
                <Show
                  when={syncInfo()?.gistId}
                  fallback={
                    <div class="settings-section">
                      <p class="settings-line muted">
                        Not enabled. Create or find a private Gist with your profile rules.
                      </p>
                      <div class="settings-actions">
                        <button
                          class="pill"
                          type="button"
                          disabled={syncBusy()}
                          onClick={() =>
                            void syncWithGist("github_sync_enable", { profilePath: null })
                          }
                        >
                          {syncBusy() ? "Syncing…" : "Enable GitHub sync"}
                        </button>
                      </div>
                      <div class="settings-actions">
                        <input
                          class="source-url"
                          type="text"
                          placeholder="Existing Gist ID or URL"
                          value={gistInput()}
                          onInput={(event) => setGistInput(event.currentTarget.value)}
                        />
                        <button
                          class="pill"
                          type="button"
                          disabled={syncBusy() || gistInput().trim() === ""}
                          onClick={() =>
                            void syncWithGist("github_sync_link", {
                              profilePath: null,
                              gistId: gistInput(),
                            })
                          }
                        >
                          Link existing Gist
                        </button>
                      </div>
                    </div>
                  }
                >
                  {(gistId) => (
                    <div class="settings-section">
                      <p class="settings-line">
                        Connected Gist: <strong>{gistId()}</strong>
                      </p>
                      <p class="settings-line muted">
                        <a
                          class="settings-url"
                          href={`https://gist.github.com/${gistId()}`}
                          target="_blank"
                          rel="noreferrer"
                        >
                          https://gist.github.com/{gistId()}
                        </a>
                      </p>
                      <Show when={syncInfo()?.lastSync}>
                        {(last) => (
                          <p class="settings-line muted">
                            Last sync {new Date(last().at * 1000).toLocaleString()}: {last().added} added,{" "}
                            {last().updated} updated, {last().removed} removed, {last().rules} rules
                          </p>
                        )}
                      </Show>
                      <div class="settings-actions">
                        <button
                          class="pill"
                          type="button"
                          disabled={syncBusy()}
                          onClick={() =>
                            void syncWithGist("github_sync_now", { profilePath: null })
                          }
                        >
                          {syncBusy() ? "Syncing…" : "Sync now"}
                        </button>
                        <button
                          class="pill"
                          type="button"
                          disabled={syncBusy()}
                          onClick={() => void disconnectSync()}
                        >
                          Disconnect
                        </button>
                        <Show
                          when={syncConfirmDelete()}
                          fallback={
                            <button
                              class="pill"
                              type="button"
                              disabled={syncBusy()}
                              onClick={() => setSyncConfirmDelete(true)}
                            >
                              Delete Gist
                            </button>
                          }
                        >
                          <button
                            class="confirm-remove"
                            type="button"
                            disabled={syncBusy()}
                            onClick={() => void deleteSync()}
                          >
                            Confirm delete
                          </button>
                          <button
                            class="confirm-cancel"
                            type="button"
                            disabled={syncBusy()}
                            onClick={() => setSyncConfirmDelete(false)}
                          >
                            Cancel
                          </button>
                        </Show>
                      </div>
                    </div>
                  )}
                </Show>
                <Show when={syncMessage()}>
                  <p class="settings-line muted">{syncMessage()}</p>
                </Show>
                <p class="settings-hint">
                  Uses a private GitHub Gist and needs the gist scope in your token.
                </p>
              </section>
            </div>
            <div class="uninstall-actions">
              <button
                class="confirm-cancel"
                type="button"
                onClick={() => setSettingsOpen(false)}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      </Show>

      <Show when={doctorOpen()}>
        <div
          class="uninstall-overlay"
          role="dialog"
          aria-modal="true"
          aria-label="Environment diagnostics"
          onClick={(event) => {
            if (event.target === event.currentTarget) setDoctorOpen(false);
          }}
        >
          <div class="uninstall-dialog doctor-dialog">
            <div class="uninstall-head">
              <div class="uninstall-title">Environment diagnostics</div>
              <div class="uninstall-subtitle">Checks from cpc doctor</div>
            </div>
            <div class="uninstall-body doctor-list">
              <For each={doctorChecks()}>
                {(check) => (
                  <div class={`doctor-row ${check.status}`}>
                    <span class="doctor-status">
                      {check.status === "fail" ? (
                        <TriangleAlert class="icon-svg" aria-hidden="true" />
                      ) : check.status === "warn" ? (
                        <CircleHelp class="icon-svg" aria-hidden="true" />
                      ) : (
                        <Check class="icon-svg" aria-hidden="true" />
                      )}
                    </span>
                    <span class="doctor-text">
                      <span class="doctor-label">{check.label}</span>
                      <span class="doctor-detail">{check.detail}</span>
                    </span>
                  </div>
                )}
              </For>
            </div>
            <div class="uninstall-actions">
              <button class="pill" type="button" onClick={() => void loadDoctor()}>
                Check again
              </button>
              <button
                class="confirm-cancel"
                type="button"
                onClick={() => setDoctorOpen(false)}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      </Show>

      <Show when={sourceDialog().open}>
        <div
          class="uninstall-overlay"
          role="dialog"
          aria-modal="true"
          aria-label={`Choose update source for ${sourceDialog().name}`}
          onClick={(event) => {
            if (event.target === event.currentTarget) closeSourceDialog();
          }}
        >
          <div class="uninstall-dialog source-dialog">
            <div class="uninstall-head">
              <div class="uninstall-title">
                Choose update source for {sourceDialog().name}
              </div>
              <div class="uninstall-subtitle">
                Pick a package or repository candidate, or paste a GitHub link.
              </div>
            </div>
            <div class="uninstall-body source-body">
              <div class="source-manual">
                <input
                  class="source-url"
                  type="text"
                  placeholder="https://github.com/owner/repo or owner/repo"
                  value={sourceDialog().manualUrl}
                  onInput={(event) =>
                    setSourceDialog((previous) => ({
                      ...previous,
                      manualUrl: event.currentTarget.value,
                    }))
                  }
                />
                <button
                  class="pill"
                  type="button"
                  disabled={sourcePreviewLoading()}
                  onClick={() => void previewSource(sourceDialog().manualUrl)}
                >
                  Check link
                </button>
              </div>
              <Show when={sourceDialog().packages.length > 0}>
                <div class="source-candidates">
                  <For each={sourceDialog().packages}>
                    {(candidate) => (
                      <button
                        class={`source-candidate${
                          sourceDialog().selectedPackage === packageKey(candidate)
                            ? " selected"
                            : ""
                        }`}
                        type="button"
                        onClick={() => selectPackageCandidate(candidate)}
                      >
                        <span class="source-candidate-head">
                          <span class="source-candidate-name">{candidate.name}</span>
                          <span class="source-candidate-stars">{candidate.source}</span>
                        </span>
                        <span class="source-candidate-meta">
                          {candidate.id}
                          {candidate.version ? ` · ${candidate.version}` : ""}
                        </span>
                      </button>
                    )}
                  </For>
                </div>
              </Show>
              <Show
                when={sourceDialog().candidates.length > 0}
                fallback={
                  <p class="uninstall-empty">
                    No likely GitHub repositories found. Paste a repository link above.
                  </p>
                }
              >
                <div class="source-candidates">
                  <For each={sourceDialog().candidates}>
                    {(candidate) => (
                      <button
                        class={`source-candidate${
                          sourceDialog().selected === candidate.fullName ? " selected" : ""
                        }`}
                        type="button"
                        disabled={sourcePreviewLoading()}
                        onClick={() => selectSourceCandidate(candidate)}
                      >
                        <span class="source-candidate-head">
                          <span class="source-candidate-name">{candidate.fullName}</span>
                          <span class="source-candidate-stars">
                            <Star class="icon-svg" aria-hidden="true" /> {candidate.stars}
                          </span>
                        </span>
                        <Show when={candidate.description}>
                          <span class="source-candidate-desc">{candidate.description}</span>
                        </Show>
                        <span class="source-candidate-meta">
                          {[candidate.language, candidate.pushedAt?.slice(0, 10)]
                            .filter(Boolean)
                            .join(" · ") || "No metadata"}
                          {candidate.archived ? " · archived" : ""}
                          {candidate.fork ? " · fork" : ""}
                        </span>
                      </button>
                    )}
                  </For>
                </div>
              </Show>
              <Show when={sourcePreviewLoading()}>
                <p class="uninstall-empty">Checking repository…</p>
              </Show>
              <Show when={sourceDialog().error}>
                <p class="source-error">{sourceDialog().error}</p>
              </Show>
              <Show
                when={sourceDialog().packages.find(
                  (candidate) => packageKey(candidate) === sourceDialog().selectedPackage,
                )}
              >
                {(candidate) => (
                  <div class="source-preview">
                    <div class="source-preview-title">{candidate().id}</div>
                    <div class="source-preview-meta">
                      {candidate().source} · {candidate().name}
                      {candidate().version ? ` · ${candidate().version}` : ""}
                    </div>
                    <div class="source-preview-asset">
                      Updates are installed through {candidate().source}.
                    </div>
                  </div>
                )}
              </Show>
              <Show when={sourceDialog().preview}>
                {(preview) => (
                  <div class="source-preview">
                    <div class="source-preview-title">{preview().fullName}</div>
                    <Show when={preview().description}>
                      <p class="source-preview-desc">{preview().description}</p>
                    </Show>
                    <div class="source-preview-meta">
                      {preview().latestTag
                        ? `Latest release: ${preview().latestTag}${preview().latestReleased ? ` (${preview().latestReleased})` : ""}`
                        : "No published release"}
                    </div>
                    <div class="source-preview-asset">
                      {preview().selectedAsset
                        ? `Installer for this platform: ${preview().selectedAsset}`
                        : "No compatible installer asset for this platform"}
                    </div>
                    <Show when={preview().compatibleAssets.length > 0}>
                      <label class="source-asset-field">
                        <span>Installer asset</span>
                        <select
                          class="source-url"
                          value={sourceDialog().asset}
                          onChange={(event) =>
                            setSourceDialog((previous) => ({
                              ...previous,
                              asset: event.currentTarget.value,
                            }))
                          }
                        >
                          <option value="">Automatic</option>
                          <For each={preview().compatibleAssets}>
                            {(asset) => <option value={asset}>{asset}</option>}
                          </For>
                        </select>
                      </label>
                    </Show>
                    <Show when={preview().warning}>
                      <p class="source-warning">{preview().warning}</p>
                    </Show>
                  </div>
                )}
              </Show>
            </div>
            <div class="uninstall-actions">
              <button
                class="confirm-cancel"
                type="button"
                onClick={() => closeSourceDialog()}
              >
                Cancel
              </button>
              <button
                class="confirm-remove"
                type="button"
                disabled={
                  sourceAdding() ||
                  sourcePreviewLoading() ||
                  (!sourceDialog().selectedPackage && !sourceDialog().preview?.selectedAsset)
                }
                onClick={() => void addSource()}
              >
                {sourceAdding() ? "Adding…" : "Add source"}
              </button>
            </div>
          </div>
        </div>
      </Show>

      <Show when={notesFor()}>
        {(update) => (
          <div
            class="uninstall-overlay"
            role="dialog"
            aria-modal="true"
            aria-label={`Release notes for ${update().name}`}
            onClick={(event) => {
              if (event.target === event.currentTarget) setNotesFor(null);
            }}
          >
            <div class="uninstall-dialog notes-dialog">
              <div class="uninstall-head">
                <div class="uninstall-title">{update().name}</div>
                <div class="uninstall-subtitle">
                  {displayVersion(update().version)} → {displayVersion(update().available)}
                  {update().provider ? ` · ${update().provider}` : ""}
                  {update().availableReleased ? ` · ${update().availableReleased}` : ""}
                </div>
              </div>
              <div class="uninstall-body notes-body">
                <Show
                  when={update().releaseNotes}
                  fallback={<p class="uninstall-empty">No release notes provided.</p>}
                >
                  {(notes) => <div class="notes-text">{notes()}</div>}
                </Show>
                <Show when={update().releaseUrl}>
                  {(url) => <div class="notes-url">{url()}</div>}
                </Show>
              </div>
              <div class="uninstall-actions">
                <button class="pill" type="button" onClick={() => setNotesFor(null)}>
                  Close
                </button>
              </div>
            </div>
          </div>
        )}
      </Show>

      <Show when={pendingPlan()}>
        {(pending) => {
          const current = () => pending().plan;
          return (
          <div class="uninstall-overlay" role="dialog" aria-modal="true" aria-label="Uninstall preview">
            <div class="uninstall-dialog">
              <div class="uninstall-head">
                <div class="uninstall-title">Uninstall {current().name}?</div>
                <div class="uninstall-subtitle">
                  {current().method === "manual" ? "Application bundle" : current().method}
                  {current().bundlePath ? ` · ${current().bundlePath}` : ""}
                  {current().command ? ` · ${current().command}` : ""}
                </div>
              </div>
              <div class="uninstall-body">
                <Show
                  when={current().items.length > 0}
                  fallback={
                    current().autoCleanup || current().notes.length === 0 ? (
                      <p class="uninstall-empty">
                        {current().autoCleanup
                          ? "Leftover files and shortcuts will be cleaned up automatically."
                          : "No leftover files were found."}
                      </p>
                    ) : null
                  }
                >
                  <div class="uninstall-toolbar">
                    <span class="uninstall-count">
                      {current().items.length} item{current().items.length === 1 ? "" : "s"} found
                    </span>
                    <button
                      class="pill"
                      type="button"
                      disabled={busy()}
                      onClick={() => toggleAllPlanItems(current())}
                    >
                      {current().items.every((item) => planSelected().has(item.id))
                        ? "Clear"
                        : "Select all"}
                    </button>
                  </div>
                  <div class="uninstall-list">
                    <For each={current().items}>
                      {(item) => (
                        <label class={`uninstall-item${item.risky ? " risky" : ""}`}>
                          <input
                            type="checkbox"
                            checked={planSelected().has(item.id)}
                            disabled={busy()}
                            onChange={() => togglePlanItem(item.id)}
                          />
                          <span class="uninstall-item-text">
                            <span class="uninstall-item-head">
                              <span class="uninstall-item-label">{item.label}</span>
                              <Show when={item.requiresAdmin}>
                                <span class="uninstall-badge">admin</span>
                              </Show>
                              <Show when={item.risky}>
                                <span class="uninstall-badge warning">shared</span>
                              </Show>
                              <span class="uninstall-item-size">{formatBytes(item.size)}</span>
                            </span>
                            <span class="uninstall-item-path" title={item.path ?? item.id}>
                              {item.path ?? item.id}
                            </span>
                            <Show when={item.note}>
                              {(note) => <span class="uninstall-item-note">{note()}</span>}
                            </Show>
                          </span>
                        </label>
                      )}
                    </For>
                  </div>
                </Show>
                <For each={current().notes}>
                  {(note) => <p class="uninstall-note">{note}</p>}
                </For>
                <Show when={current().adminRequired && planSelected().size > 0}>
                  <p class="uninstall-admin-note">
                    Administrator authorisation will be requested when needed.
                  </p>
                </Show>
              </div>
              <div class="uninstall-actions">
                <button
                  class="confirm-cancel"
                  type="button"
                  disabled={busy()}
                  onClick={closeUninstallPlan}
                >
                  Cancel
                </button>
                <button
                  class="confirm-remove"
                  type="button"
                  disabled={busy()}
                  onClick={() => void confirmUninstall(current(), pending().key)}
                >
                  Uninstall
                </button>
              </div>
            </div>
          </div>
          );
        }}
      </Show>
    </div>
  );
}

export default App;
