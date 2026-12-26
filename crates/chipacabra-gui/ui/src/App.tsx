import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import CircleArrowUp from "lucide-solid/icons/circle-arrow-up";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import {
  languagePreference,
  message as uiMessage,
  plural as tPlural,
  setLanguagePreference,
  t,
  tMessage,
  type TranslationKey,
} from "./i18n";
import type {
  ActiveInstallSnapshot,
  ActiveOperation,
  Activity,
  AppsSubTab,
  BlockedUpdate,
  CheckProgress,
  CheckView,
  CleanupProgress,
  CliUpdateInfo,
  ConflictPick,
  ConflictResolution,
  ConflictSide,
  DeviceLogin,
  DoctorCheck,
  DoctorFixReport,
  FailedUpdate,
  GistSummary,
  GithubStatus,
  GroupMode,
  HistoryEntry,
  InspectorTarget,
  BatchPlanItem,
  BatchUninstallSelection,
  InstallBatchFinished,
  InstallProgress,
  InstallResult,
  InstallStageEvent,
  InstallSummary,
  LearnAppResult,
  LeftoverBatchSummary,
  LeftoverSummary,
  LeftoverView,
  LocalizedText,
  MaintenanceAction,
  NavTab,
  PackageCandidate,
  Phase,
  ProviderGroup,
  QuarantineEntry,
  RepoPreview,
  SourceCandidate,
  SelfUpdateInfo,
  SelfUpdateProgress,
  SourceDialogState,
  SyncConflict,
  SyncInfo,
  SyncOutcome,
  TextMessage,
  ThemeMode,
  IconColor,
  TouchIdStatus,
  UndoReport,
  UninstallBatchProgress,
  UninstallBatchResult,
  UninstallBatchSummary,
  UninstallPlan,
  UninstallSummary,
  Uninstalling,
  UnmanagedView,
  UpToDateView,
  UpdateView,
  WslAppView,
  WslCheckProgress,
  WslGroup,
} from "./types";
import {
  CLOSED_SOURCE_DIALOG,
  NO_SOURCE_FILTER,
  activityDetail,
  activityTooltip,
  applyTheme,
  displayVersion,
  firstErrorLine,
  formatBytes,
  formatElapsed,
  formatInstallResultDetail,
  formatInstallStage,
  formatLeftoverTooltip,
  formatUninstallTooltip,
  formatWarningDetail,
  installProgressFraction,
  isEffectiveDarkTheme,
  isElevationCancelled,
  isPendingReboot,
  isSystemUpdate,
  keyOf,
  matchesNameOrPackage,
  mergeBy,
  normalizeIconColor,
  packageKey,
  pathOverlaps,
  plural,
  readStoredIconColor,
  readStoredTheme,
  resolveText,
  storeIconColor,
  upToDateEntry,
  upToDateKeyOf,
} from "./utils";
import { ActivityView } from "./components/ActivityView";
import { AppsDock, AppsView } from "./components/AppsView";
import { CleanupView } from "./components/CleanupView";
import {
  BatchUninstallDialog,
  DoctorDialog,
  SettingsDialog,
  SourceDialog,
  UninstallDialog,
  WslProgressDialog,
} from "./components/Dialogs";
import { Inspector, type ResolvedInspector } from "./components/Inspector";
import { Sidebar } from "./components/Sidebar";
import { Toolbar } from "./components/Toolbar";
import { UpdatesView } from "./components/UpdatesView";

const ACTIVITY_LIMIT = 200;

function conflictKey(conflict: SyncConflict): string {
  return `${conflict.provider}\u0000${conflict.distro ?? ""}\u0000${conflict.name}`;
}

function selfUpdateProgressLabel(progress: SelfUpdateProgress): string {
  if (progress.total != null && progress.total > 0) {
    const percent = Math.min(100, Math.round((progress.downloaded / progress.total) * 100));
    return t("selfUpdate.progress", {
      percent,
      downloaded: formatBytes(progress.downloaded),
      total: formatBytes(progress.total),
    });
  }
  return t("selfUpdate.progressUnknown", { downloaded: formatBytes(progress.downloaded) });
}

function App() {
  const initialTheme = readStoredTheme();
  const [theme, setTheme] = createSignal<ThemeMode>(initialTheme);
  applyTheme(initialTheme);
  const [iconColor, setIconColor] = createSignal<IconColor>(readStoredIconColor());
  void invoke<string>("get_icon_color")
    .then((saved) => {
      const normalized = normalizeIconColor(saved);
      setIconColor(normalized);
      storeIconColor(normalized);
      return invoke("set_icon_color", {
        color: normalized,
        darkTheme: isEffectiveDarkTheme(theme()),
      });
    })
    .catch(() => {
      // Ignore when running outside Tauri (e.g. unit tests or browser preview).
    });

  const [activeTab, setActiveTab] = createSignal<NavTab>("updates");
  const [appsSubTab, setAppsSubTab] = createSignal<AppsSubTab>("all");
  const [groupMode, setGroupMode] = createSignal<GroupMode>("flat");
  const [collapsedProviders, setCollapsedProviders] = createSignal<Set<string>>(new Set());

  const [updates, setUpdates] = createSignal<UpdateView[]>([]);
  const [skipped, setSkipped] = createSignal<UpdateView[]>([]);
  const [upToDate, setUpToDate] = createSignal<UpToDateView[]>([]);
  const [unmanaged, setUnmanaged] = createSignal<UnmanagedView[]>([]);
  const [wslApps, setWslApps] = createSignal<WslAppView[]>([]);
  const [leftovers, setLeftovers] = createSignal<LeftoverView[]>([]);
  const [errors, setErrors] = createSignal<LocalizedText[]>([]);

  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [inspectorTarget, setInspectorTarget] = createSignal<InspectorTarget | null>(null);
  const [inspectorMobileOpen, setInspectorMobileOpen] = createSignal(false);

  const [query, setQuery] = createSignal("");
  const [providerFilter, setProviderFilter] = createSignal<string | null>(null);
  const [filterOpen, setFilterOpen] = createSignal(false);

  const [activeOperations, setActiveOperations] = createSignal<ActiveOperation[]>([]);
  const [phase, setPhase] = createSignal<Phase>("checking");
  const [checkProgress, setCheckProgress] = createSignal<CheckProgress>({
    label: "Preparing check",
    percent: 0,
    message: uiMessage("progress.preparingCheck"),
  });
  const [checkStages, setCheckStages] = createSignal<CheckProgress[]>([]);

  const [wslChecking, setWslChecking] = createSignal(false);
  const [wslCheckId, setWslCheckId] = createSignal<number | null>(null);
  const [wslProgress, setWslProgress] = createSignal<CheckProgress>({
    label: "Preparing WSL2 check",
    percent: 0,
    message: uiMessage("progress.preparingWsl"),
  });
  const [wslStages, setWslStages] = createSignal<CheckProgress[]>([]);
  const [wslDetailsOpen, setWslDetailsOpen] = createSignal(false);
  const [wslError, setWslError] = createSignal<string | null>(null);

  const [progress, setProgress] = createSignal<InstallProgress | null>(null);
  const [installStage, setInstallStage] = createSignal<InstallStageEvent | null>(null);
  const [stageStartedAt, setStageStartedAt] = createSignal<number | null>(null);
  const [clockTick, setClockTick] = createSignal(Date.now());
  const [activity, setActivity] = createSignal<Activity[]>([]);
  const [checkError, setCheckError] = createSignal<string | null>(null);
  const [installError, setInstallError] = createSignal<string | null>(null);
  const [elevationCancelled, setElevationCancelled] = createSignal<string[] | null>(null);
  const [uninstallError, setUninstallError] = createSignal<string | null>(null);
  const [leftoverError, setLeftoverError] = createSignal<string | null>(null);
  const [syncError, setSyncError] = createSignal<LocalizedText | null>(null);
  const [blocked, setBlocked] = createSignal<BlockedUpdate[]>([]);
  const [installFailures, setInstallFailures] = createSignal<FailedUpdate[]>([]);
  const [uninstallFailures, setUninstallFailures] = createSignal<FailedUpdate[]>([]);
  const [uninstallSelection, setUninstallSelection] = createSignal<Set<string>>(new Set());
  const [pendingBatchPlan, setPendingBatchPlan] = createSignal<BatchPlanItem[] | null>(null);
  const [batchPlanSelections, setBatchPlanSelections] = createSignal<Record<string, string[]>>({});
  const [uninstallingBatch, setUninstallingBatch] = createSignal<UninstallBatchProgress | null>(
    null,
  );

  const [skippingKey, setSkippingKey] = createSignal<string | null>(null);
  const [restoringKey, setRestoringKey] = createSignal<string | null>(null);
  const [confirmLeftover, setConfirmLeftover] = createSignal<string | null>(null);
  const [cleaningLeftover, setCleaningLeftover] = createSignal<string | null>(null);
  const [cleanupProgress, setCleanupProgress] = createSignal<CleanupProgress | null>(null);
  const [stoppingCleanup, setStoppingCleanup] = createSignal(false);
  const [logPath, setLogPath] = createSignal<string | null>(null);

  const [expandedDistros, setExpandedDistros] = createSignal<Set<string>>(new Set());
  const [skippedOpen, setSkippedOpen] = createSignal(false);

  const [pendingPlan, setPendingPlan] = createSignal<{ key: string; plan: UninstallPlan } | null>(
    null,
  );
  const [planLoading, setPlanLoading] = createSignal(false);
  const [planSelected, setPlanSelected] = createSignal<Set<string>>(new Set());
  const [uninstalling, setUninstalling] = createSignal<Uninstalling | null>(null);

  const [learning, setLearning] = createSignal<string | null>(null);
  const [doctorChecks, setDoctorChecks] = createSignal<DoctorCheck[]>([]);
  const [doctorOpen, setDoctorOpen] = createSignal(false);
  const [doctorFixing, setDoctorFixing] = createSignal(false);
  const [doctorFixReport, setDoctorFixReport] = createSignal<DoctorFixReport | null>(null);
  const [doctorFixError, setDoctorFixError] = createSignal<string | null>(null);
  const [settingsOpen, setSettingsOpen] = createSignal(false);
  const [selfUpdate, setSelfUpdate] = createSignal<SelfUpdateInfo | null>(null);
  const [selfUpdateBusy, setSelfUpdateBusy] = createSignal(false);
  const [selfUpdateMessage, setSelfUpdateMessage] = createSignal<string | null>(null);
  const [selfUpdateError, setSelfUpdateError] = createSignal<string | null>(null);
  const [selfUpdateProgress, setSelfUpdateProgress] = createSignal<SelfUpdateProgress | null>(
    null,
  );
  const [selfUpdateDismissed, setSelfUpdateDismissed] = createSignal(false);
  const [cliUpdate, setCliUpdate] = createSignal<CliUpdateInfo | null>(null);
  const [cliUpdateBusy, setCliUpdateBusy] = createSignal(false);
  const [cliUpdateMessage, setCliUpdateMessage] = createSignal<string | null>(null);
  const [cliUpdateError, setCliUpdateError] = createSignal<string | null>(null);
  const [cliUpdateProgress, setCliUpdateProgress] = createSignal<SelfUpdateProgress | null>(
    null,
  );
  const [githubStatus, setGithubStatus] = createSignal<GithubStatus | null>(null);
  const [githubError, setGithubError] = createSignal<string | null>(null);
  const [githubBusy, setGithubBusy] = createSignal(false);
  const [githubLogin, setGithubLogin] = createSignal<DeviceLogin | null>(null);
  const [githubTokenInput, setGithubTokenInput] = createSignal("");
  const [githubTokenOpen, setGithubTokenOpen] = createSignal(false);
  const [syncInfo, setSyncInfo] = createSignal<SyncInfo | null>(null);
  const [syncBusy, setSyncBusy] = createSignal(false);
  const [syncMessage, setSyncMessage] = createSignal<string | null>(null);
  const [syncConflicts, setSyncConflicts] = createSignal<SyncConflict[]>([]);
  const [syncResolutions, setSyncResolutions] = createSignal<
    Record<string, ConflictResolution>
  >({});
  const [touchIdStatus, setTouchIdStatus] = createSignal<TouchIdStatus | null>(null);
  const [touchIdBusy, setTouchIdBusy] = createSignal(false);
  const [touchIdError, setTouchIdError] = createSignal<string | null>(null);
  const [syncConfirmDelete, setSyncConfirmDelete] = createSignal(false);
  const [gistInput, setGistInput] = createSignal("");
  const [gists, setGists] = createSignal<GistSummary[]>([]);
  const [stoppingInstall, setStoppingInstall] = createSignal(false);
  const [quarantine, setQuarantine] = createSignal<QuarantineEntry[]>([]);

  const [sourceDialog, setSourceDialog] = createSignal<SourceDialogState>(CLOSED_SOURCE_DIALOG);
  const [sourcePreviewLoading, setSourcePreviewLoading] = createSignal(false);
  const [sourceAdding, setSourceAdding] = createSignal(false);

  let searchInput: HTMLInputElement | undefined;
  let nextActivityId = 1;
  let activeCheck = 0;
  let lastStageMarker: string | null = null;

  const busy = createMemo(
    () =>
      phase() !== "ready" ||
      activeOperations().length > 0 ||
      uninstalling() !== null ||
      uninstallingBatch() !== null ||
      planLoading() ||
      cleaningLeftover() !== null ||
      cleanupProgress() !== null ||
      skippingKey() !== null ||
      restoringKey() !== null ||
      selfUpdateBusy() ||
      cliUpdateBusy() ||
      doctorFixing(),
  );

  const globalOperationActive = createMemo(() =>
    activeOperations().some((operation) => operation.global),
  );

  const hardBusy = createMemo(
    () =>
      phase() === "checking" ||
      globalOperationActive() ||
      selfUpdateBusy() ||
      cliUpdateBusy() ||
      doctorFixing(),
  );

  const cleanupBusy = createMemo(
    () =>
      hardBusy() ||
      cleaningLeftover() !== null ||
      cleanupProgress() !== null ||
      activeOperations().some(
        (operation) => operation.kind === "leftover" || operation.kind === "maintenance",
      ),
  );

  function matchesOperation(
    operation: ActiveOperation,
    target: { keys?: string[]; identities?: string[]; paths?: string[]; providers?: string[] },
  ): boolean {
    if (operation.global) return true;
    if (target.keys?.some((key) => operation.keys.includes(key))) return true;
    if (
      target.identities?.some((identity) =>
        operation.identities.includes(identity.toLowerCase()),
      )
    ) {
      return true;
    }
    if (target.providers?.some((provider) => operation.providers.includes(provider))) {
      return true;
    }
    return Boolean(
      target.paths?.some((path) =>
        operation.paths.some((claimed) => pathOverlaps(claimed, path)),
      ),
    );
  }

  function updateOperationBlocked(update: UpdateView): boolean {
    const identities = update.bundleId ? [`bundle:${update.bundleId.toLowerCase()}`] : [];
    return activeOperations().some((operation) =>
      matchesOperation(operation, {
        keys: [keyOf(update)],
        identities,
        paths: [update.installPath, update.executablePath].filter(
          (path): path is string => Boolean(path),
        ),
      }),
    );
  }

  function upToDateOperationBlocked(app: UpToDateView): boolean {
    const identities = app.bundleId ? [`bundle:${app.bundleId.toLowerCase()}`] : [];
    return activeOperations().some((operation) =>
      matchesOperation(operation, {
        keys: [upToDateKeyOf(app)],
        identities,
        paths: [app.installPath, app.executablePath].filter(
          (path): path is string => Boolean(path),
        ),
      }),
    );
  }

  function keyOperationBlocked(key: string): boolean {
    return activeOperations().some((operation) =>
      matchesOperation(operation, {
        keys: [key],
        identities: [`key:${key.toLowerCase()}`],
      }),
    );
  }

  function leftoverOperationBlocked(item: LeftoverView): boolean {
    return activeOperations().some((operation) =>
      matchesOperation(operation, {
        identities: [`leftover:${item.id}`],
        paths: item.path ? [item.path] : [],
      }),
    );
  }

  function maintenanceOperationBlocked(
    action: MaintenanceAction,
    path: string | null = null,
  ): boolean {
    const provider =
      action.provider === "wsl"
        ? `wsl:${action.target ?? action.id.split(":")[1] ?? ""}`
        : action.provider === "flatpak-runtime"
          ? "flatpak"
          : action.provider;
    return activeOperations().some((operation) =>
      matchesOperation(operation, {
        providers: [provider],
        paths: [...action.paths, ...(path ? [path] : [])],
      }),
    );
  }

  const selectedAppKeys = createMemo(() => {
    const selected = uninstallSelection();
    const keys = upToDate()
      .filter((app) => selected.has(upToDateKeyOf(app)))
      .map(upToDateKeyOf);
    for (const app of wslApps()) {
      if (selected.has(app.key)) keys.push(app.key);
    }
    return keys;
  });

  const leftoverTotal = createMemo(() =>
    leftovers().reduce((total, item) => total + (item.sizeBytes ?? 0), 0),
  );

  const applicationUpdates = createMemo(() => updates().filter((update) => !isSystemUpdate(update)));
  const systemUpdates = createMemo(() => updates().filter(isSystemUpdate));
  const applicationSkipped = createMemo(() =>
    skipped().filter((update) => !isSystemUpdate(update)),
  );
  const tabUpdates = createMemo(() => {
    switch (activeTab()) {
      case "system":
        return systemUpdates();
      case "updates":
        return applicationUpdates();
      default:
        return updates();
    }
  });

  const updateProviders = createMemo(() => {
    const counts = new Map<string, number>();
    for (const update of tabUpdates()) {
      counts.set(update.provider, (counts.get(update.provider) ?? 0) + 1);
    }
    return [...counts.entries()].sort(([left], [right]) => left.localeCompare(right));
  });

  const appProviders = createMemo(() => {
    const counts = new Map<string, number>();
    for (const app of upToDate()) {
      counts.set(app.provider, (counts.get(app.provider) ?? 0) + 1);
    }
    const providers = [...counts.entries()].sort(([left], [right]) => left.localeCompare(right));
    if (wslApps().length > 0) {
      providers.push(["wsl", wslApps().length]);
    }
    if (unmanaged().length > 0) {
      providers.push([NO_SOURCE_FILTER, unmanaged().length]);
    }
    return providers;
  });

  const activeProviders = createMemo(() =>
    activeTab() === "apps" ? appProviders() : updateProviders(),
  );

  const cleanupProviders = createMemo(() => {
    const counts = new Map<string, number>();
    for (const update of updates()) {
      counts.set(update.provider, (counts.get(update.provider) ?? 0) + 1);
    }
    for (const app of upToDate()) {
      counts.set(app.provider, (counts.get(app.provider) ?? 0) + 1);
    }
    return [...counts.entries()]
      .map(([provider, count]) => ({ provider, count }))
      .sort((left, right) => left.provider.localeCompare(right.provider));
  });

  const filteredUpdates = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    return tabUpdates().filter((update) => {
      if (provider !== null && update.provider !== provider) return false;
      return matchesNameOrPackage(needle, update.name, update.package);
    });
  });

  const hostFiltered = createMemo(() => filteredUpdates().filter((update) => !update.wslDistro));

  const providerGroups = createMemo<ProviderGroup[]>(() => {
    const map = new Map<string, UpdateView[]>();
    for (const update of hostFiltered()) {
      const list = map.get(update.provider) ?? [];
      list.push(update);
      map.set(update.provider, list);
    }
    return [...map.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([provider, list]) => ({ provider, updates: list }));
  });

  const wslGroups = createMemo<WslGroup[]>(() => {
    if (activeTab() !== "updates") return [];
    const groups = new Map<string, UpdateView[]>();
    for (const update of filteredUpdates()) {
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

  const filteredUpToDate = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    if (provider === "wsl" || provider === NO_SOURCE_FILTER) return [];
    return upToDate().filter(
      (app) =>
        (provider === null || app.provider === provider) &&
        matchesNameOrPackage(needle, app.name, app.source),
    );
  });

  const filteredWslApps = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    if (provider !== null && provider !== "wsl") return [];
    return wslApps().filter((app) => matchesNameOrPackage(needle, app.name, app.package));
  });

  const allWslSelected = createMemo(() => {
    const visible = filteredWslApps();
    return visible.length > 0 && visible.every((app) => uninstallSelection().has(app.key));
  });

  const filteredUnmanaged = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    if (provider !== null && provider !== NO_SOURCE_FILTER) return [];
    return unmanaged().filter((app) => matchesNameOrPackage(needle, app.name, null));
  });

  const filteredLeftovers = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return leftovers();
    return leftovers().filter((item) =>
      [
        item.name,
        resolveText(item.detailMessage, item.detail),
        resolveText(item.reasonMessage, item.reason ?? ""),
        item.path ?? "",
        item.kind,
      ]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  });

  const filteredActivity = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return activity();
    return activity().filter((item) =>
      [item.name, activityDetail(item), activityTooltip(item)]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  });

  const selectedCount = createMemo(
    () =>
      tabUpdates().filter((update) => !update.wslDistro && selected().has(keyOf(update))).length,
  );

  const selectedApplicationCount = createMemo(
    () => applicationUpdates().filter((update) => selected().has(keyOf(update))).length,
  );

  const allAppsSelected = createMemo(() => {
    const visible = filteredUpToDate();
    return (
      visible.length > 0 &&
      visible.every((app) => uninstallSelection().has(upToDateKeyOf(app)))
    );
  });

  const allVisibleSelected = createMemo(() => {
    const visible = hostFiltered().filter((update) => !isPendingReboot(update));
    return visible.length > 0 && visible.every((update) => selected().has(keyOf(update)));
  });

  const resolvedInspector = createMemo<ResolvedInspector>(() => {
    const target = inspectorTarget();
    if (!target) return null;
    switch (target.kind) {
      case "update": {
        const found = updates().find((item) => keyOf(item) === target.key);
        return found ? { kind: "update", item: found } : null;
      }
      case "skipped": {
        const found = skipped().find((item) => keyOf(item) === target.key);
        return found ? { kind: "skipped", item: found } : null;
      }
      case "upToDate": {
        const found = upToDate().find((item) => upToDateKeyOf(item) === target.key);
        return found ? { kind: "upToDate", item: found } : null;
      }
      case "unmanaged": {
        const found = unmanaged().find((item) => item.name === target.name);
        return found ? { kind: "unmanaged", item: found } : null;
      }
      case "leftover": {
        const found = leftovers().find((item) => item.id === target.id);
        return found ? { kind: "leftover", item: found } : null;
      }
      case "activity": {
        const found = activity().find((item) => item.id === target.id);
        return found ? { kind: "activity", item: found } : null;
      }
    }
  });

  const selectedAppsUninstallBlocked = createMemo(() => {
    if (hardBusy()) return true;
    return selectedAppKeys().some((key) => keyOperationBlocked(key));
  });

  const selectedUpdatesUninstallBlocked = createMemo(() => {
    if (hardBusy()) return true;
    const keys = applicationUpdates()
      .filter((update) => selected().has(keyOf(update)))
      .map(keyOf);
    return keys.some((key) => keyOperationBlocked(key));
  });

  const pendingUninstallBlocked = createMemo(() => {
    if (hardBusy()) return true;
    const pending = pendingPlan();
    return pending ? keyOperationBlocked(pending.key) : false;
  });

  const pendingBatchUninstallBlocked = createMemo(() => {
    if (hardBusy()) return true;
    const pending = pendingBatchPlan();
    return pending ? pending.some((entry) => keyOperationBlocked(entry.key)) : false;
  });

  const inspectorUninstallBlocked = createMemo(() => {
    if (hardBusy()) return true;
    const current = resolvedInspector();
    if (!current) return true;
    switch (current.kind) {
      case "update":
      case "skipped":
        return updateOperationBlocked(current.item);
      case "upToDate":
        return upToDateOperationBlocked(current.item);
      default:
        return true;
    }
  });

  const inspectorCleanBlocked = createMemo(() => {
    if (cleanupBusy()) return true;
    const current = resolvedInspector();
    return current?.kind === "leftover" ? leftoverOperationBlocked(current.item) : true;
  });

  const toolbarInfo = createMemo(() => {
    switch (activeTab()) {
      case "updates": {
        const appUpdates = applicationUpdates();
        const appSkipped = applicationSkipped();
        const wslCount = appUpdates.filter((item) => item.wslDistro).length;
        const parts = [t("toolbar.updatesAvailable", { count: appUpdates.length })];
        if (wslCount > 0) parts.push(t("toolbar.updatesWsl", { count: wslCount }));
        if (appSkipped.length > 0) {
          parts.push(t("toolbar.updatesSkipped", { count: appSkipped.length }));
        }
        return { title: t("tab.updates"), meta: parts.join(" · ") };
      }
      case "system":
        return {
          title: t("tab.system"),
          meta: tPlural(systemUpdates().length, "status.updatesAvailable"),
        };
      case "apps":
        return {
          title: t("tab.apps"),
          meta: t("toolbar.appsMeta", {
            upToDate: upToDate().length,
            unmanaged: unmanaged().length,
          }),
        };
      case "cleanup":
        return {
          title: t("tab.cleanup"),
          meta: tPlural(leftovers().length, "cleanup.detected"),
        };
      case "activity":
        return {
          title: t("tab.activity"),
          meta: tPlural(activity().length, "activity.recentCount"),
        };
    }
  });

  const installStageLabel = createMemo(() => {
    const stage = installStage();
    const label = formatInstallStage(stage) || t("status.stage.preparing");
    const started = stageStartedAt();
    if (stage?.stage === "installing" && started !== null) {
      const seconds = Math.max(0, Math.floor((clockTick() - started) / 1000));
      return `${label} · ${formatElapsed(seconds)}`;
    }
    return label;
  });

  const cleanupTitle = (task: CleanupProgress) => {
    if (task.kind === "maintenance" && task.actionId) {
      if (task.actionId.startsWith("wsl:")) {
        const parts = task.actionId.split(":");
        const distro = parts[1] ?? "";
        const key = parts.slice(2).join(":");
        const title = t(`maintenance.wsl.${key}.title` as TranslationKey);
        return distro ? `${title} · ${distro}` : title;
      }
      return t(`maintenance.${task.actionId}.title` as TranslationKey);
    }
    return task.label;
  };

  const cleanupPercent = (task: CleanupProgress) => {
    if (task.total == null || task.total <= 0) return null;
    const done =
      task.kind === "leftovers"
        ? Math.min(task.done + 1, task.total)
        : Math.min(task.done, task.total);
    return Math.max(0, Math.min(100, Math.round((done / task.total) * 100)));
  };

  const statusText = createMemo(() => {
    if (phase() === "checking") return t("status.checking", { percent: checkProgress().percent });
    if (phase() === "installing") {
      const current = progress();
      if (!current) return t("status.preparingInstall");
      return `${current.done + 1}/${current.total} · ${current.name} · ${installStageLabel()}`;
    }
    const cleaning = cleanupProgress();
    if (cleaning) {
      return t("status.cleaning", { label: cleanupTitle(cleaning) });
    }
    const batch = uninstallingBatch();
    if (batch) {
      return t("status.uninstallingBatch", {
        done: batch.done + 1,
        total: batch.total,
        name: batch.name,
      });
    }
    const removing = uninstalling();
    if (removing) return t("status.uninstalling", { name: removing.name });
    if (
      checkError() ||
      installError() ||
      uninstallError() ||
      leftoverError() ||
      installFailures().length > 0 ||
      uninstallFailures().length > 0
    ) {
      return t("status.error");
    }
    if (wslChecking() && updates().length === 0 && skipped().length === 0) {
      return t("status.checkingWsl");
    }
    const count = updates().length;
    if (count === 0) {
      const stale = leftovers().length;
      if (stale > 0) return tPlural(stale, "status.leftoversCanClean");
      if (skipped().length > 0) return tPlural(skipped().length, "status.skippedCount");
      return t("status.upToDate");
    }
    return tPlural(count, "status.updatesAvailable");
  });

  function updateTheme(mode: ThemeMode) {
    setTheme(mode);
    applyTheme(mode);
    void invoke("set_icon_color", {
      color: iconColor(),
      darkTheme: isEffectiveDarkTheme(mode),
    }).catch(() => {});
  }

  function updateIconColor(color: IconColor) {
    setIconColor(color);
    storeIconColor(color);
    void invoke("set_icon_color", {
      color,
      darkTheme: isEffectiveDarkTheme(theme()),
    }).catch(() => {});
  }

  function selectTab(tab: NavTab) {
    setActiveTab(tab);
    setProviderFilter(null);
    setFilterOpen(false);
    setQuery("");
    // Keep the overview visible instead of selecting the first row automatically.
    setInspectorTarget(null);
  }

  function focusInspector(target: InspectorTarget) {
    setInspectorTarget(target);
    setInspectorMobileOpen(true);
  }

  function pushActivity(item: Omit<Activity, "id">) {
    setActivity((previous) =>
      [{ id: nextActivityId++, ...item }, ...previous].slice(0, ACTIVITY_LIMIT),
    );
  }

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

  function applyInstalledUpdate(update: UpdateView) {
    const key = keyOf(update);
    if (!update.wslDistro && !isSystemUpdate(update)) {
      const incoming = upToDateEntry(update);
      const names = new Set([update.name, incoming.name]);
      setUpToDate((previous) => [
        ...previous.filter((app) => !names.has(app.name)),
        incoming,
      ]);
    }
    removeUpdates((candidate) => keyOf(candidate) === key);
    setSelected(
      (previous) => new Set([...previous].filter((selectedKey) => selectedKey !== key)),
    );
    setInspectorTarget((previous) =>
      previous?.kind === "update" && previous.key === key ? null : previous,
    );
  }

  async function loadWslCheck(checkId: number, token: number) {
    setWslCheckId(checkId);
    setWslProgress({ label: "Initializing WSL2", percent: 0, message: uiMessage("progress.initializingWsl") });
    setWslStages([]);
    setWslError(null);
    let failed = false;
    try {
      const result = await invoke<CheckView>("check_wsl_updates", {
        profilePath: null,
        checkId,
      });
      if (token !== activeCheck) return;
      setUpdates((previous) => mergeBy(previous, result.updates, keyOf));
      setSkipped((previous) => mergeBy(previous, result.skipped ?? [], keyOf));
      setUpToDate((previous) => mergeBy(previous, result.upToDate ?? [], (item) => item.name));
      setWslApps((previous) => mergeBy(previous, result.wslApps ?? [], (app) => app.key));
      setLeftovers((previous) => mergeBy(previous, result.leftovers ?? [], (item) => item.id));
      setUnmanaged((previous) => mergeBy(previous, result.unmanaged ?? [], (item) => item.name));
      if (result.errors.length > 0) {
        setErrors((previous) => [...previous, ...result.errors]);
      }
    } catch (error) {
      if (token !== activeCheck) return;
      failed = true;
      const message = String(error);
      setWslError(message);
      setWslProgress({ label: "WSL2 check failed", percent: 100, message: uiMessage("progress.wslFailed") });
      setErrors((previous) => [
        ...previous,
        uiMessage("activity.checkWslFailed", { error: message }),
      ]);
    } finally {
      if (token === activeCheck) {
        setWslCheckId(null);
        setWslChecking(false);
        if (!failed) {
          setWslProgress({ label: "WSL2 check finished", percent: 100, message: uiMessage("progress.wslFinished") });
        }
      }
    }
  }

  async function runCheck(clearActionErrors = false, background = false) {
    const token = ++activeCheck;
    if (clearActionErrors) {
      setInstallError(null);
      setUninstallError(null);
      setLeftoverError(null);
      setInstallFailures([]);
    }
    if (!background) {
      setPhase("checking");
      setCheckProgress({ label: "Preparing check", percent: 0, message: uiMessage("progress.preparingCheck") });
      setCheckStages([]);
      setWslChecking(false);
      setWslCheckId(null);
      setWslProgress({ label: "Preparing WSL2 check", percent: 0, message: uiMessage("progress.preparingWsl") });
      setWslStages([]);
      setWslDetailsOpen(false);
      setWslError(null);
      setCheckError(null);
      setProgress(null);
      setConfirmLeftover(null);
      setBlocked([]);
      closeUninstallPlan();
    }
    try {
      const result = await invoke<CheckView>("check_updates", { profilePath: null });
      if (token !== activeCheck) return;
      setUpdates(result.updates);
      setSkipped(result.skipped ?? []);
      setUpToDate(result.upToDate ?? []);
      setWslApps(result.wslApps ?? []);
      setErrors(result.errors);
      setLeftovers(result.leftovers ?? []);
      setUnmanaged(result.unmanaged ?? []);
      setSyncError(result.syncError ?? null);
      if (
        providerFilter() !== null &&
        !result.updates.some((update) => update.provider === providerFilter())
      ) {
        setProviderFilter(null);
      }
      const available = new Set(
        result.updates.filter((update) => !isPendingReboot(update)).map(keyOf),
      );
      setSelected((previous) => new Set([...previous].filter((key) => available.has(key))));
      if (result.wslPending && typeof result.checkId === "number") {
        setWslChecking(true);
        void loadWslCheck(result.checkId, token);
      }
    } catch (error) {
      if (token !== activeCheck) return;
      if (background) {
        pushActivity({
          name: t("nav.updates"),
          ok: false,
          detail: String(error),
          tooltip: String(error),
        });
        return;
      }
      setUpdates([]);
      setSkipped([]);
      setUpToDate([]);
      setWslApps([]);
      setErrors([]);
      setLeftovers([]);
      setUnmanaged([]);
      setSyncError(null);
      setWslChecking(false);
      setCheckError(String(error));
    } finally {
      if (!background && token === activeCheck) setPhase("ready");
    }
  }

  async function cleanLeftover(item: LeftoverView) {
    if (cleanupBusy() || leftoverOperationBlocked(item)) return;
    setCleaningLeftover(item.id);
    setLeftoverError(null);
    setCleanupProgress({
      kind: "leftovers",
      label: item.name,
      current: item.name,
      done: 0,
      total: 1,
      cancellable: true,
    });
    try {
      const summary = await invoke<LeftoverSummary>("clean_leftover", { id: item.id });
      if (summary.logPath) setLogPath(summary.logPath);
      pushActivity({
        name: summary.name,
        ok: true,
        detail: formatWarningDetail(t("activity.cleanedUp"), summary.warnings),
        tooltip: formatLeftoverTooltip(summary.removed, summary.notes, summary.warnings),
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
          detail: uiMessage("activity.alreadyRemoved"),
          tooltip: message,
        });
        return;
      }
      setLeftoverError(message);
      pushActivity({ name: item.name, ok: false, detail: message, tooltip: message });
    } finally {
      setCleaningLeftover(null);
      setCleanupProgress(null);
      setStoppingCleanup(false);
    }
  }

  async function cleanLeftoverMany(items: LeftoverView[]) {
    const allowed = items.filter((item) => !leftoverOperationBlocked(item));
    if (allowed.length === 0 || cleanupBusy()) return;
    setConfirmLeftover(null);
    setLeftoverError(null);
    setCleanupProgress({
      kind: "leftovers",
      label: t("cleanup.deleteAll"),
      current: allowed[0]?.name ?? null,
      done: 0,
      total: allowed.length,
      cancellable: true,
    });
    try {
      const summary = await invoke<LeftoverBatchSummary>("clean_leftovers", {
        items: allowed.map((item) => ({ id: item.id, name: item.name })),
      });
      let cleaned = 0;
      for (const result of summary?.results ?? []) {
        if (result.ok && result.summary) {
          const detail = result.summary;
          if (detail.logPath) setLogPath(detail.logPath);
          pushActivity({
            name: detail.name,
            ok: true,
            detail: formatWarningDetail(t("activity.cleanedUp"), detail.warnings),
            tooltip: formatLeftoverTooltip(detail.removed, detail.notes, detail.warnings),
          });
          setLeftovers((previous) =>
            previous.filter((entry) => entry.id !== result.id),
          );
          cleaned += 1;
        } else {
          const message = result.error ?? "cleanup failed";
          if (message.includes("leftover was not found")) {
            setLeftovers((previous) =>
              previous.filter((entry) => entry.id !== result.id),
            );
            pushActivity({
              name: result.name,
              ok: true,
              detail: uiMessage("activity.alreadyRemoved"),
              tooltip: message,
            });
          } else {
            setLeftoverError(message);
            pushActivity({
              name: result.name,
              ok: false,
              detail: message,
              tooltip: message,
            });
          }
        }
      }
      if (cleaned > 0) void loadQuarantine();
      if (summary?.cancelled) {
        pushActivity({
          name: t("cleanup.deleteAll"),
          ok: true,
          detail: uiMessage("activity.cleanupStopped"),
          tooltip: uiMessage("activity.cleanupStopped"),
        });
      }
    } catch (error) {
      const message = String(error);
      setLeftoverError(message);
      pushActivity({
        name: t("cleanup.deleteAll"),
        ok: false,
        detail: message,
        tooltip: message,
      });
    } finally {
      setCleanupProgress(null);
      setStoppingCleanup(false);
    }
  }

  async function stopCleanup() {
    if (stoppingCleanup()) return;
    setStoppingCleanup(true);
    try {
      const operation = activeOperations().find(
        (item) => item.kind === "leftover" || item.kind === "maintenance",
      );
      if (operation) await invoke("cancel_operation", { id: operation.id });
      else await invoke("cancel_cleanup");
    } catch {
      setStoppingCleanup(false);
    }
  }

  let installInFlight = false;

  async function skipUpdate(update: UpdateView) {
    if (isSystemUpdate(update)) return;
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
      pushActivity({
        name: update.name,
        ok: true,
        detail: uiMessage("activity.skippedDetail", {
          version: displayVersion(update.available),
        }),
        tooltip: uiMessage("activity.skippedTooltip", {
          name: update.name,
          available: update.available,
        }),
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
      setUpdates((previous) => mergeBy(previous, [restored], keyOf));
      setInspectorTarget({ kind: "update", key: keyOf(restored) });
      pushActivity({
        name: update.name,
        ok: true,
        detail: uiMessage("activity.restoredDetail", {
          version: displayVersion(restored.available),
        }),
        tooltip: uiMessage("activity.restoredTooltip", {
          name: update.name,
          version: restored.available,
        }),
      });
    } catch (error) {
      const message = String(error);
      pushActivity({ name: update.name, ok: false, detail: message, tooltip: message });
    } finally {
      setRestoringKey(null);
    }
  }

  async function loadActiveOperations() {
    try {
      const loaded = await invoke<ActiveOperation[] | null>("active_operations");
      setActiveOperations(Array.isArray(loaded) ? loaded : []);
    } catch {
      // The active operation list is advisory; backend claims remain authoritative.
    }
  }

  async function loadHistory() {
    try {
      const entries = await invoke<HistoryEntry[]>("operation_history");
      if (entries.length === 0) return;
      const items: Activity[] = entries
        .slice()
        .reverse()
        .slice(0, ACTIVITY_LIMIT)
        .map((entry) => ({
          id: nextActivityId++,
          name: entry.name,
          ok: entry.ok,
          detail: entry.detail,
          tooltip: entry.detail,
          timestamp: entry.timestamp,
          history: entry,
        }));
      setActivity((previous) => (previous.length > 0 ? previous : items));
    } catch {
      // History is optional.
    }
  }

  async function resumeActiveInstall(): Promise<boolean> {
    try {
      const snapshot = await invoke<ActiveInstallSnapshot | null>("resume_active_install");
      if (!snapshot) return false;
      setPhase("installing");
      setProgress(snapshot.progress);
      setInstallStage(snapshot.stage);
      lastStageMarker = snapshot.stage
        ? `${snapshot.stage.key}:${snapshot.stage.stage}`
        : null;
      const now = Date.now();
      setStageStartedAt(now);
      setClockTick(now);
      if (snapshot.logPath) setLogPath(snapshot.logPath);
      return true;
    } catch {
      return false;
    }
  }

  async function loadQuarantine() {
    try {
      setQuarantine(await invoke<QuarantineEntry[]>("quarantine_list"));
    } catch {
      // Quarantine undo is optional.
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
        detail: tPlural(report.restoredPaths.length, "activity.restoredPaths"),
        tooltip:
          [
            ...report.restoredPaths.map((path) => t("activity.restoredLine", { path })),
            ...report.warnings.map((warning) => t("activity.warningLine", { warning })),
          ].join("\n") || t("activity.restoredFromQuarantine"),
      });
      void loadQuarantine();
      void runCheck(true, true);
    } catch (error) {
      const message = String(error);
      pushActivity({ name: latest.label, ok: false, detail: message, tooltip: message });
    }
  }

  async function loadDoctor() {
    try {
      setDoctorChecks(await invoke<DoctorCheck[]>("doctor_checks"));
    } catch {
      // Diagnostics are optional.
    }
  }

  async function fixDoctorAll() {
    setDoctorFixing(true);
    setDoctorFixError(null);
    setDoctorFixReport(null);
    try {
      const report = await invoke<DoctorFixReport>("doctor_fix", { profilePath: null });
      setDoctorChecks(report.checks);
      setDoctorFixReport(report);
      if (report.shouldRecheck) {
        void runCheck(true, true);
      }
    } catch (error) {
      setDoctorFixError(String(error));
    } finally {
      setDoctorFixing(false);
    }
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

  async function checkSelfUpdate(options: { manual?: boolean } = {}) {
    const manual = options.manual !== false;
    setSelfUpdateBusy(true);
    if (manual) {
      setSelfUpdateError(null);
      setSelfUpdateMessage(null);
    }
    try {
      const result = await invoke<SelfUpdateInfo | null>("self_update_check");
      setSelfUpdate(result);
      if (result) {
        setSelfUpdateDismissed(false);
      } else if (manual) {
        setSelfUpdateMessage(t("settings.selfUpdateUpToDate"));
      }
    } catch (error) {
      if (manual) setSelfUpdateError(String(error));
    } finally {
      setSelfUpdateBusy(false);
    }
  }

  async function installSelfUpdate() {
    setSelfUpdateBusy(true);
    setSelfUpdateError(null);
    setSelfUpdateProgress(null);
    try {
      await invoke("self_update_install");
      setSelfUpdate(null);
      setSelfUpdateMessage(t("settings.selfUpdateInstalled"));
    } catch (error) {
      setSelfUpdateError(String(error));
    } finally {
      setSelfUpdateBusy(false);
      setSelfUpdateProgress(null);
    }
  }

  async function checkCliUpdate(options: { manual?: boolean } = {}) {
    const manual = options.manual !== false;
    setCliUpdateBusy(true);
    if (manual) {
      setCliUpdateError(null);
      setCliUpdateMessage(null);
    }
    try {
      const result = await invoke<CliUpdateInfo | null>("cli_update_check");
      setCliUpdate(result);
      if (!result && manual) setCliUpdateMessage(t("settings.cliUpdateUpToDate"));
    } catch (error) {
      if (manual) setCliUpdateError(String(error));
    } finally {
      setCliUpdateBusy(false);
    }
  }

  async function installCliUpdate() {
    setCliUpdateBusy(true);
    setCliUpdateError(null);
    setCliUpdateMessage(null);
    setCliUpdateProgress(null);
    try {
      await invoke("cli_update_install");
      setCliUpdate(null);
      setCliUpdateMessage(t("settings.cliUpdateInstalled"));
    } catch (error) {
      setCliUpdateError(String(error));
    } finally {
      setCliUpdateBusy(false);
      setCliUpdateProgress(null);
    }
  }

  function openSettings() {
    setSettingsOpen(true);
    setGithubError(null);
    setTouchIdError(null);
    void loadTouchId();
    void invokeGithub<GithubStatus>("github_status").then((status) => {
      if (status) {
        setGithubStatus(status);
        if (status.authenticated) void loadGists();
      }
    });
    void invokeGithub<SyncInfo>("github_sync_info").then((info) => {
      if (info) setSyncInfo(info);
    });
  }

  async function loadGists() {
    const list = await invokeGithub<GistSummary[]>("github_sync_list_gists");
    if (list) setGists(list);
  }

  async function loadTouchId() {
    try {
      const status = await invoke<TouchIdStatus | null>("touch_id_status");
      if (status) setTouchIdStatus(status);
    } catch {
      setTouchIdStatus(null);
    }
  }

  async function enableTouchId() {
    setTouchIdBusy(true);
    setTouchIdError(null);
    try {
      const status = await invoke<TouchIdStatus>("enable_touch_id");
      setTouchIdStatus(status);
    } catch (error) {
      setTouchIdError(String(error));
    } finally {
      setTouchIdBusy(false);
    }
  }

  async function startGithubLogin() {
    setGithubBusy(true);
    setGithubError(null);
    setGithubLogin(null);
    const login = await invokeGithub<DeviceLogin>("github_login_start");
    if (login) {
      setGithubLogin(login);
      void invokeGithub("github_open_browser", { url: login.verificationUri });
      const status = await invokeGithub<GithubStatus>("github_login_poll");
      if (status) {
        setGithubStatus(status);
        setGithubError(null);
        if (status.authenticated) void loadGists();
      }
    }
    setGithubLogin(null);
    setGithubBusy(false);
  }

  async function cancelGithubLogin() {
    setGithubError(null);
    await invokeGithub("github_login_cancel");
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
      if (status.authenticated) void loadGists();
    }
    setGithubBusy(false);
  }

  async function logoutGithub() {
    setGithubBusy(true);
    setGithubError(null);
    const status = await invokeGithub<GithubStatus>("github_logout");
    if (status) {
      setGithubStatus(status);
      setGists([]);
    }
    setGithubBusy(false);
  }

  function applySyncOutcome(outcome: SyncOutcome) {
    if (outcome.gistId) {
      setSyncInfo((previous) => ({
        ...(previous ?? { lastSync: null }),
        gistId: outcome.gistId,
      }));
    }
    if (outcome.report) {
      const report = outcome.report;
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
      setSyncMessage(
        t("settings.syncMessage", {
          added: report.added,
          updated: report.updated,
          removed: report.removed,
          rules: report.rules,
        }),
      );
      setSyncConflicts([]);
      setSyncResolutions({});
      setSyncError(null);
      void loadGists();
    }
    if (outcome.conflicts && outcome.conflicts.length > 0) {
      setSyncConflicts(outcome.conflicts);
      setSyncMessage(null);
    }
  }

  async function syncWithGist(command: string, args: Record<string, unknown>) {
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    setSyncConflicts([]);
    setSyncResolutions({});
    const outcome = await invokeGithub<SyncOutcome>(command, args);
    if (outcome) applySyncOutcome(outcome);
    setSyncBusy(false);
  }

  async function resolveSyncConflicts(picks: ConflictPick[]) {
    const chosen = { ...syncResolutions() };
    for (const pick of picks) {
      chosen[conflictKey(pick.conflict)] = {
        name: pick.conflict.name,
        provider: pick.conflict.provider,
        distro: pick.conflict.distro ?? null,
        side: pick.side,
      };
    }
    setSyncResolutions(chosen);
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    const outcome = await invokeGithub<SyncOutcome>("github_sync_resolve", {
      profilePath: null,
      resolutions: Object.values(chosen),
    });
    if (outcome) applySyncOutcome(outcome);
    setSyncBusy(false);
  }

  async function deleteSync() {
    setSyncBusy(true);
    setGithubError(null);
    setSyncMessage(null);
    setSyncConflicts([]);
    setSyncResolutions({});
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
    setSyncConflicts([]);
    setSyncResolutions({});
    const info = await invokeGithub<SyncInfo>("github_sync_disconnect");
    if (info) {
      setSyncInfo(info);
      setSyncMessage(null);
    }
    setSyncBusy(false);
  }

  function closeSourceDialog() {
    setSourceDialog((previous) => ({ ...previous, open: false }));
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
          githubResult.status === "rejected"
            ? t("activity.githubSearchFailed", { error: String(githubResult.reason) })
            : null,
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
        error: t("activity.enterRepo"),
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
      setSourceDialog((previous) => ({ ...previous, preview: null, error: String(error) }));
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
        : t("activity.sourceGithub", { repo: result.repo });
      closeSourceDialog();
      setUnmanaged((previous) => previous.filter((item) => item.name !== dialog.name));
      setUpToDate((previous) => previous.filter((item) => item.name !== dialog.name));
      if (result.update) {
        setUpdates((previous) => mergeBy(previous, [result.update!], keyOf));
      } else if (result.skipped) {
        setSkipped((previous) => mergeBy(previous, [result.skipped!], keyOf));
      } else if (result.upToDate) {
        setUpToDate((previous) => mergeBy(previous, [result.upToDate!], (app) => app.name));
      }
      pushActivity({
        name: dialog.name,
        ok: true,
        detail: uiMessage("activity.foundSource", { repo: result.repo }),
        tooltip: result.update
          ? uiMessage("activity.sourceUpdated", {
              name: dialog.name,
              source: sourceLabel,
              from: displayVersion(result.update.version),
              to: displayVersion(result.update.available),
            })
          : result.skipped
            ? uiMessage("activity.sourceSkipped", {
                name: dialog.name,
                source: sourceLabel,
                version: result.skipped.available,
              })
            : uiMessage("activity.sourceUpToDate", {
                name: dialog.name,
                source: sourceLabel,
              }),
      });
      if (result.checkError) {
        pushActivity({
          name: dialog.name,
          ok: false,
          detail: uiMessage("activity.sourceCheckFailed"),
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
    const keys = tabUpdates()
      .filter(
        (update) => !update.wslDistro && !isPendingReboot(update) && selected().has(keyOf(update)),
      )
      .map(keyOf);
    await installKeys(keys);
  }

  async function installKeys(keys: string[], elevateMode: "auto" | "never" = "auto") {
    if (installInFlight || activeOperations().length > 0 || phase() !== "ready") return;
    installInFlight = true;
    setStoppingInstall(false);
    try {
      setPhase("installing");
      setInstallError(null);
      setElevationCancelled(null);
      setUninstallError(null);
      setInstallFailures([]);
      setProgress(null);
      setInstallStage(null);
      setStageStartedAt(null);
      lastStageMarker = null;
      closeUninstallPlan();
      closeBatchUninstall();
      try {
        const summary = await invoke<InstallSummary>("install_updates", {
          profilePath: null,
          keys,
          elevateMode,
        });
        if (summary.logPath) setLogPath(summary.logPath);
      } catch (error) {
        const message = String(error);
        if (isElevationCancelled(message)) {
          setElevationCancelled(keys);
        } else {
          setInstallError(message);
        }
      }
      setInstallStage(null);
      setStageStartedAt(null);
      setPhase("ready");
    } finally {
      setStoppingInstall(false);
      installInFlight = false;
    }
  }

  async function stopInstall() {
    if (stoppingInstall()) return;
    setStoppingInstall(true);
    try {
      const operation = activeOperations().find((item) => item.kind === "install");
      if (operation) await invoke("cancel_operation", { id: operation.id });
      else await invoke("cancel_install");
    } catch {
      setStoppingInstall(false);
    }
  }

  function closeUninstallPlan() {
    setPendingPlan(null);
    setPlanSelected(new Set<string>());
  }

  function closeBatchUninstall() {
    setPendingBatchPlan(null);
    setBatchPlanSelections({});
  }

  async function openBatchUninstall(keys: string[]) {
    if (keys.length === 0 || hardBusy()) return;
    setPlanLoading(true);
    setPendingBatchPlan(null);
    setBatchPlanSelections({});
    setUninstallError(null);
    try {
      const plans = await invoke<BatchPlanItem[]>("plan_uninstall_batch", { keys });
      const selections: Record<string, string[]> = {};
      for (const entry of plans) {
        selections[entry.key] = entry.plan.items
          .filter((item) => item.enabled)
          .map((item) => item.id);
      }
      setBatchPlanSelections(selections);
      setPendingBatchPlan(plans);
    } catch (error) {
      const message = String(error);
      setUninstallError(message);
      pushActivity({
        name: t("action.uninstallSelected"),
        ok: false,
        detail: message,
        tooltip: message,
      });
    } finally {
      setPlanLoading(false);
    }
  }

  function toggleBatchPlanItem(key: string, id: string) {
    setBatchPlanSelections((previous) => {
      const current = previous[key] ?? [];
      return {
        ...previous,
        [key]: current.includes(id) ? current.filter((value) => value !== id) : [...current, id],
      };
    });
  }

  function toggleAllBatchPlanItems(key: string, plan: UninstallPlan) {
    setBatchPlanSelections((previous) => {
      const current = previous[key] ?? [];
      const allSelected = plan.items.every((item) => current.includes(item.id));
      return {
        ...previous,
        [key]: allSelected ? [] : plan.items.map((item) => item.id),
      };
    });
  }

  function toggleAppSelection(app: UpToDateView) {
    const key = upToDateKeyOf(app);
    setUninstallSelection((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function toggleWslAppSelection(app: WslAppView) {
    setUninstallSelection((previous) => {
      const next = new Set(previous);
      if (next.has(app.key)) next.delete(app.key);
      else next.add(app.key);
      return next;
    });
  }

  function toggleAllWslApps() {
    const visible = filteredWslApps();
    setUninstallSelection((previous) => {
      const next = new Set(previous);
      if (allWslSelected()) {
        for (const app of visible) next.delete(app.key);
      } else {
        for (const app of visible) next.add(app.key);
      }
      return next;
    });
  }

  function toggleAllApps() {
    const visible = filteredUpToDate();
    setUninstallSelection((previous) => {
      const next = new Set(previous);
      if (allAppsSelected()) {
        for (const app of visible) next.delete(upToDateKeyOf(app));
      } else {
        for (const app of visible) next.add(upToDateKeyOf(app));
      }
      return next;
    });
  }

  function uninstallSelectedUpdates() {
    const keys = applicationUpdates()
      .filter((update) => selected().has(keyOf(update)))
      .map(keyOf);
    void openBatchUninstall(keys);
  }

  function uninstallSelectedApps() {
    void openBatchUninstall(selectedAppKeys());
  }

  function uninstallWslGroup(group: WslGroup) {
    const chosen = group.updates.filter((update) => selected().has(keyOf(update)));
    const keys = (chosen.length > 0 ? chosen : group.updates).map(keyOf);
    void openBatchUninstall(keys);
  }

  async function confirmBatchUninstall() {
    const pending = pendingBatchPlan();
    if (!pending || pending.length === 0) return;
    if (hardBusy() || pending.some((entry) => keyOperationBlocked(entry.key))) return;
    const selections: BatchUninstallSelection[] = pending.map((entry) => ({
      key: entry.key,
      selected: batchPlanSelections()[entry.key] ?? [],
    }));
    const keys = pending.map((entry) => entry.key);
    closeBatchUninstall();
    setUninstallingBatch({
      done: 0,
      total: pending.length,
      key: pending[0]!.key,
      name: pending[0]!.plan.name,
      package: "",
    });
    setUninstallFailures([]);
    setUninstallError(null);
    try {
      const summary = await invoke<UninstallBatchSummary>("uninstall_apps", {
        keys,
        selections,
        elevateMode: "auto",
      });
      if (summary.logPath) setLogPath(summary.logPath);
    } catch (error) {
      setUninstallError(String(error));
    } finally {
      setUninstallingBatch(null);
      void loadQuarantine();
    }
  }

  async function openUninstallPlan(key: string, name: string) {
    const target = updates().find((update) => keyOf(update) === key);
    if (target && isSystemUpdate(target)) return;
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
      pushActivity({ name, ok: false, detail: message, tooltip: message });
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
    if (hardBusy() || keyOperationBlocked(key)) return;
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
        Number(Boolean(summary.resetPermissions));
      pushActivity({
        name: summary.name,
        ok: true,
        detail: formatWarningDetail(t("activity.uninstalled"), summary.warnings),
        tooltip: formatUninstallTooltip(count, summary.command, summary.warnings),
      });
      removeUpdates((update) => keyOf(update) === key);
      setSkipped((previous) => previous.filter((update) => keyOf(update) !== key));
      setUpToDate((previous) => previous.filter((app) => upToDateKeyOf(app) !== key));
      setWslApps((previous) => previous.filter((app) => app.key !== key));
      setSelected(
        (previous) => new Set([...previous].filter((selectedKey) => selectedKey !== key)),
      );
      setUninstallSelection(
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

  function toggleCheck(update: UpdateView) {
    const key = keyOf(update);
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function toggleAllVisible() {
    const visible = hostFiltered().filter((update) => !isPendingReboot(update));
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

  function toggleProviderGroup(provider: string) {
    setCollapsedProviders((previous) => {
      const next = new Set(previous);
      if (next.has(provider)) next.delete(provider);
      else next.add(provider);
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

  function installWslGroup(group: WslGroup) {
    const chosen = group.updates.filter((update) => selected().has(keyOf(update)));
    const keys = (chosen.length > 0 ? chosen : group.updates).map(keyOf);
    void installKeys(keys);
  }

  async function revealPath(path: string) {
    try {
      await invoke("reveal_path", { path });
    } catch (error) {
      pushActivity({
        name: t("activity.revealPath"),
        ok: false,
        detail: String(error),
        tooltip: `${path}\n${String(error)}`,
      });
    }
  }

  async function openExternalUrl(url: string) {
    try {
      await invoke("open_url", { url });
    } catch (error) {
      pushActivity({
        name: t("activity.openLink"),
        ok: false,
        detail: String(error),
        tooltip: `${url}\n${String(error)}`,
      });
    }
  }

  function handleKeyDown(event: KeyboardEvent) {
    const target = event.target as HTMLElement | null;
    const inField =
      target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.tagName === "SELECT";

    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      searchInput?.focus();
      return;
    }
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "r") {
      event.preventDefault();
      if (!busy()) void runCheck(true);
      return;
    }
    if (event.key === "Escape") {
      if (settingsOpen()) setSettingsOpen(false);
      else if (doctorOpen()) setDoctorOpen(false);
      else if (wslDetailsOpen()) setWslDetailsOpen(false);
      else if (sourceDialog().open) closeSourceDialog();
      else if (pendingPlan()) closeUninstallPlan();
      else if (pendingBatchPlan()) closeBatchUninstall();
      else if (filterOpen()) setFilterOpen(false);
      else if (inspectorMobileOpen()) setInspectorMobileOpen(false);
      return;
    }
    if (inField) return;
    if (event.key === "/") {
      event.preventDefault();
      searchInput?.focus();
    } else if (event.key === "1") {
      selectTab("updates");
    } else if (event.key === "2") {
      selectTab("system");
    } else if (event.key === "3") {
      selectTab("apps");
    } else if (event.key === "4") {
      selectTab("cleanup");
    } else if (event.key === "5") {
      selectTab("activity");
    }
  }

  document.addEventListener("keydown", handleKeyDown);

  let disposed = false;
  const unlisteners: Array<() => void> = [];
  const track = (promise: Promise<() => void>) => {
    void promise.then((unlisten) => {
      if (disposed) unlisten();
      else unlisteners.push(unlisten);
    });
  };

  track(
    listen<ActiveOperation[]>("operations-changed", (event) => {
      setActiveOperations(Array.isArray(event.payload) ? event.payload : []);
    }),
  );
  track(
    listen<SelfUpdateProgress>("self-update-progress", (event) => {
      const payload = event.payload;
      if (payload.source === "cli") setCliUpdateProgress(payload);
      else setSelfUpdateProgress(payload);
    }),
  );
  track(
    listen<CheckProgress>("check-progress", (event) => {
      const next = event.payload;
      setCheckProgress(next);
      setCheckStages((previous) => {
        const last = previous[previous.length - 1];
        if (last && last.label === next.label && last.percent === next.percent) return previous;
        return [...previous, next];
      });
    }),
  );
  track(
    listen<WslCheckProgress>("wsl-check-progress", (event) => {
      const payload = event.payload;
      if (payload.checkId !== wslCheckId()) return;
      const next = {
        label: payload.label,
        percent: payload.percent,
        message: payload.message,
      };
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
      if (phase() === "ready" && !busy()) void runCheck();
    }),
  );
  track(
    listen<InstallBatchFinished>("install-batch-finished", (event) => {
      setPhase("ready");
      setStoppingInstall(false);
      setProgress(null);
      setInstallStage(null);
      setStageStartedAt(null);
      if (event.payload.logPath) setLogPath(event.payload.logPath);
      void runCheck(false, true);
    }),
  );
  track(
    listen<InstallProgress>("install-progress", (event) => {
      setProgress(event.payload);
      setInstallStage(null);
      lastStageMarker = null;
      const now = Date.now();
      setStageStartedAt(now);
      setClockTick(now);
    }),
  );
  track(
    listen<InstallStageEvent>("install-stage", (event) => {
      const payload = event.payload;
      const marker = `${payload.key}:${payload.stage}`;
      if (lastStageMarker !== marker) {
        lastStageMarker = marker;
        const now = Date.now();
        setStageStartedAt(now);
        setClockTick(now);
      }
      setInstallStage(payload);
    }),
  );
  track(
    listen<CleanupProgress>("cleanup-progress", (event) => {
      setCleanupProgress(event.payload);
    }),
  );
  track(
    listen("cleanup-finished", () => {
      setCleanupProgress(null);
      setStoppingCleanup(false);
    }),
  );
  track(
    listen<UninstallBatchProgress>("uninstall-progress", (event) => {
      setUninstallingBatch(event.payload);
    }),
  );
  track(
    listen<UninstallBatchResult>("uninstall-result", (event) => {
      const result = event.payload;
      if (result.ok) {
        const summary = result.summary;
        const count =
          (summary?.removedPaths.length ?? 0) +
          (summary?.removedRegistryKeys.length ?? 0) +
          (summary?.forgottenReceipts?.length ?? 0) +
          (summary?.stoppedServices?.length ?? 0) +
          Number(Boolean(summary?.resetPermissions));
        pushActivity({
          name: result.name,
          ok: true,
          detail: formatWarningDetail(t("activity.uninstalled"), summary?.warnings ?? []),
          tooltip: formatUninstallTooltip(count, summary?.command ?? null, summary?.warnings ?? []),
        });
        if (summary?.logPath) setLogPath(summary.logPath);
        removeUpdates((update) => keyOf(update) === result.key);
        setSkipped((previous) => previous.filter((update) => keyOf(update) !== result.key));
        setUpToDate((previous) => previous.filter((app) => upToDateKeyOf(app) !== result.key));
        setWslApps((previous) => previous.filter((app) => app.key !== result.key));
        setSelected(
          (previous) => new Set([...previous].filter((selectedKey) => selectedKey !== result.key)),
        );
        setUninstallSelection(
          (previous) => new Set([...previous].filter((selectedKey) => selectedKey !== result.key)),
        );
      } else {
        const message = result.error ?? t("activity.uninstallFailed");
        setUninstallFailures((previous) => [
          ...previous.filter((item) => item.key !== result.key),
          { key: result.key, name: result.name, error: message },
        ]);
        pushActivity({ name: result.name, ok: false, detail: message, tooltip: message });
      }
    }),
  );
  track(
    listen<InstallResult>("install-result", (event) => {
      const result = event.payload;
      setInstallStage(null);
      if (result.ok) {
        const matched = updates().find((update) => keyOf(update) === result.key);
        if (matched) applyInstalledUpdate(matched);
        setBlocked((previous) => previous.filter((item) => item.key !== result.key));
        setInstallFailures((previous) => previous.filter((item) => item.key !== result.key));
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
        setInstallFailures((previous) => [
          ...previous.filter((item) => item.key !== result.key),
          {
            key: result.key,
            name: result.name,
            error: result.error ?? t("activity.updateFailed"),
          },
        ]);
      }
      const { detail, tooltip } = formatInstallResultDetail(
        result.ok,
        result.error,
        result.blockers,
      );
      pushActivity({
        name: result.name,
        ok: result.ok,
        detail,
        tooltip,
      });
    }),
  );

  const clockTimer = setInterval(() => {
    if (phase() === "installing") setClockTick(Date.now());
  }, 1000);

  onCleanup(() => {
    disposed = true;
    clearInterval(clockTimer);
    document.removeEventListener("keydown", handleKeyDown);
    for (const unlisten of unlisteners) unlisten();
  });

  queueMicrotask(() => {
    void loadActiveOperations();
    void loadHistory();
    void loadDoctor();
    void loadTouchId();
    void loadQuarantine();
    void checkSelfUpdate({ manual: false });
    void checkCliUpdate({ manual: false });
    void resumeActiveInstall().then((resumed) => {
      if (!resumed) void runCheck();
    });
  });

  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
  const hasError = () =>
    Boolean(
      checkError() ||
        installError() ||
        uninstallError() ||
        leftoverError() ||
        installFailures().length > 0 ||
        uninstallFailures().length > 0,
    );

  function retryFailedUpdates() {
    const keys = installFailures().map((item) => item.key);
    if (keys.length > 0) void installKeys(keys);
  }

  function retryFailedUninstalls() {
    const keys = uninstallFailures().map((item) => item.key);
    if (keys.length > 0) void openBatchUninstall(keys);
  }

  function continueWithoutAdmin() {
    const keys = elevationCancelled();
    setElevationCancelled(null);
    if (keys && keys.length > 0) void installKeys(keys, "never");
  }

  return (
    <div class={`window${isMac ? " mac" : ""}`}>
      <Show when={isMac}>
        <div class="rail-drag" data-tauri-drag-region />
      </Show>

      <Sidebar
        iconColor={iconColor()}
        activeTab={activeTab()}
        onSelectTab={selectTab}
        updatesCount={applicationUpdates().length}
        systemCount={systemUpdates().length}
        appsCount={upToDate().length + unmanaged().length}
        leftoversCount={leftovers().length}
        leftoverBytes={leftoverTotal()}
        activityCount={activity().length}
        wslChecking={wslChecking()}
        wslProgress={wslProgress()}
        wslDetailsOpen={wslDetailsOpen()}
        onOpenWslDetails={() => setWslDetailsOpen(true)}
        quarantine={quarantine()}
        busy={busy()}
        onUndoLast={() => void undoLast()}
        doctorChecks={doctorChecks()}
        doctorOpen={doctorOpen()}
        onOpenDoctor={() => setDoctorOpen(true)}
        onOpenSettings={openSettings}
      />

      <main class="workspace">
        <Toolbar
          activeTab={activeTab()}
          title={toolbarInfo().title}
          meta={toolbarInfo().meta}
          query={query()}
          onQueryChange={setQuery}
          searchRef={(el) => {
            searchInput = el;
          }}
          providers={activeProviders()}
          providerFilter={providerFilter()}
          filterOpen={filterOpen()}
          onToggleFilter={() => setFilterOpen((open) => !open)}
          onSelectProvider={(provider) => {
            setProviderFilter(provider);
            setFilterOpen(false);
          }}
          groupMode={groupMode()}
          onToggleGroupMode={() =>
            setGroupMode((mode) => (mode === "flat" ? "provider" : "flat"))
          }
          busy={busy()}
          onRefresh={() => void runCheck(true)}
        />

        <div class="stage">
          <Show when={!selfUpdateDismissed() ? selfUpdate() : null}>
            {(update) => (
              <div class="notice ok self-update-banner" role="status">
                <span class="notice-icon">
                  <CircleArrowUp class="icon-svg" aria-hidden="true" />
                </span>
                <span class="notice-body">
                  <span class="notice-title">
                    {t("banner.selfUpdateTitle", { version: update().version })}
                  </span>
                  <span class="notice-text">
                    {selfUpdateBusy() && selfUpdateProgress()
                      ? selfUpdateProgressLabel(selfUpdateProgress()!)
                      : t("banner.selfUpdateText", { version: update().version })}
                  </span>
                  <span class="notice-actions">
                    <button
                      class="btn btn-sm btn-primary"
                      type="button"
                      disabled={selfUpdateBusy()}
                      onClick={() => void installSelfUpdate()}
                    >
                      {selfUpdateBusy()
                        ? t("banner.selfUpdateInstalling")
                        : t("banner.selfUpdateInstall")}
                    </button>
                    <button
                      class="btn btn-sm"
                      type="button"
                      disabled={selfUpdateBusy()}
                      onClick={() => setSelfUpdateDismissed(true)}
                    >
                      {t("banner.dismiss")}
                    </button>
                  </span>
                </span>
              </div>
            )}
          </Show>

          <Show when={blocked().length > 0}>
            <div class="notice warning">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">{t("banner.blockedTitle")}</span>
                <For each={blocked()}>
                  {(entry) => (
                    <span class="blocker-row">
                      <span class="notice-text">
                        {entry.name}:{" "}
                        {entry.blockers
                          .map((blocker) =>
                            t("banner.blockerPid", { name: blocker.name, pid: blocker.pid }),
                          )
                          .join(", ")}
                        {entry.closeError ? ` — ${entry.closeError}` : ""}
                      </span>
                      <button
                        class="btn btn-sm"
                        type="button"
                        disabled={busy()}
                        onClick={() => void closeBlockersAndRetry(entry)}
                      >
                        {t("banner.closeRetry")}
                      </button>
                    </span>
                  )}
                </For>
              </span>
            </div>
          </Show>

          <Show when={installFailures().length > 0}>
            <div class="notice error">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">
                  {t("banner.installFailuresTitle", { count: installFailures().length })}
                </span>
                <ul class="notice-list failed-list">
                  <For each={installFailures()}>
                    {(entry) => (
                      <li title={entry.error}>
                        <strong>{entry.name}</strong> — {firstErrorLine(entry.error)}
                      </li>
                    )}
                  </For>
                </ul>
                <span class="notice-actions">
                  <button
                    class="btn btn-sm"
                    type="button"
                    disabled={busy()}
                    onClick={() => retryFailedUpdates()}
                  >
                    {t("banner.retryFailed")}
                  </button>
                  <button
                    class="btn btn-sm"
                    type="button"
                    onClick={() => selectTab("activity")}
                  >
                    {t("banner.openActivity")}
                  </button>
                </span>
              </span>
            </div>
          </Show>

          <Show when={elevationCancelled()}>
            <div class="notice warning">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">{t("banner.elevationCancelledTitle")}</span>
                <span class="notice-text">{t("banner.elevationCancelledText")}</span>
                <span class="notice-actions">
                  <button
                    class="btn btn-sm"
                    type="button"
                    disabled={busy()}
                    onClick={() => continueWithoutAdmin()}
                  >
                    {t("banner.continueWithoutAdmin")}
                  </button>
                  <button
                    class="btn btn-sm"
                    type="button"
                    onClick={() => setElevationCancelled(null)}
                  >
                    {t("banner.dismiss")}
                  </button>
                </span>
              </span>
            </div>
          </Show>

          <Show when={uninstallFailures().length > 0}>
            <div class="notice error">
              <span class="notice-icon">
                <TriangleAlert class="icon-svg" aria-hidden="true" />
              </span>
              <span class="notice-body">
                <span class="notice-title">
                  {t("banner.uninstallFailuresTitle", { count: uninstallFailures().length })}
                </span>
                <ul class="notice-list failed-list">
                  <For each={uninstallFailures()}>
                    {(entry) => (
                      <li title={entry.error}>
                        <strong>{entry.name}</strong> — {firstErrorLine(entry.error)}
                      </li>
                    )}
                  </For>
                </ul>
                <span class="notice-actions">
                  <button
                    class="btn btn-sm"
                    type="button"
                    disabled={busy()}
                    onClick={() => retryFailedUninstalls()}
                  >
                    {t("banner.retryFailed")}
                  </button>
                </span>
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
                  <span class="notice-title">{t("banner.checkErrorTitle")}</span>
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
                  <span class="notice-title">{t("banner.installErrorTitle")}</span>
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
                  <span class="notice-title">{t("banner.uninstallErrorTitle")}</span>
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
                  <span class="notice-title">{t("banner.leftoverErrorTitle")}</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={errors().length > 0}>
            <div class="notice-details">
              <details>
                <summary>
                  <span class="notice-icon">
                    <TriangleAlert class="icon-svg" aria-hidden="true" />
                  </span>
                  <span>
                    {errors().length === 1
                      ? t("banner.providerErrorsOne")
                      : t("banner.providerErrorsMany", { count: errors().length })}
                  </span>
                </summary>
                <ul class="notice-list">
                  <For each={errors()}>
                    {(error) => <li>{resolveText(error)}</li>}
                  </For>
                </ul>
              </details>
              <button
                class="btn btn-sm"
                type="button"
                disabled={busy()}
                onClick={() => void runCheck(true)}
              >
                {t("banner.retryCheck")}
              </button>
            </div>
          </Show>

          <Show when={syncError()}>
            {(message) => (
              <div class="notice warning">
                <span class="notice-icon">
                  <TriangleAlert class="icon-svg" aria-hidden="true" />
                </span>
                <span class="notice-body">
                  <span class="notice-title">{t("banner.syncErrorTitle")}</span>
                  <span class="notice-text">{resolveText(message())}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={activeTab() === "updates" || activeTab() === "system"}>
            <UpdatesView
              phase={phase()}
              checkProgress={checkProgress()}
              checkStages={checkStages()}
              wslChecking={wslChecking()}
              updates={tabUpdates()}
              systemMode={activeTab() === "system"}
              hostFiltered={hostFiltered()}
              providerGroups={providerGroups()}
              groupMode={groupMode()}
              collapsedProviders={collapsedProviders()}
              onToggleProviderGroup={toggleProviderGroup}
              wslGroups={wslGroups()}
              expandedDistros={expandedDistros()}
              onToggleDistro={toggleDistro}
              onInstallWslGroup={installWslGroup}
              onUninstallWslGroup={uninstallWslGroup}
              skipped={activeTab() === "system" ? [] : applicationSkipped()}
              skippedOpen={skippedOpen()}
              onToggleSkipped={() => setSkippedOpen((open) => !open)}
              selected={selected()}
              inspectorTarget={inspectorTarget()}
              uninstalling={uninstalling()}
              skippingKey={skippingKey()}
              restoringKey={restoringKey()}
              busy={busy()}
              allVisibleSelected={allVisibleSelected()}
              query={query()}
              checkError={checkError()}
              onToggleCheck={toggleCheck}
              onToggleAllVisible={toggleAllVisible}
              onFocusUpdate={(update) => focusInspector({ kind: "update", key: keyOf(update) })}
              onFocusSkipped={(update) => focusInspector({ kind: "skipped", key: keyOf(update) })}
              onQuickUpdate={(update) => void installKeys([keyOf(update)])}
              onSkip={(update) => void skipUpdate(update)}
              onRestoreSkipped={(update) => void restoreSkipped(update)}
            />
          </Show>

          <Show when={activeTab() === "apps"}>
            <AppsView
              subTab={appsSubTab()}
              onSubTabChange={setAppsSubTab}
              upToDate={filteredUpToDate()}
              unmanaged={filteredUnmanaged()}
              wslApps={filteredWslApps()}
              totalUpToDate={upToDate().length}
              totalWsl={wslApps().length}
              totalUnmanaged={unmanaged().length}
              inspectorTarget={inspectorTarget()}
              selectedKeys={uninstallSelection()}
              allSelected={allAppsSelected()}
              onToggleAppCheck={toggleAppSelection}
              onToggleAllApps={toggleAllApps}
              onFocusUpToDate={(app) =>
                focusInspector({ kind: "upToDate", key: upToDateKeyOf(app) })
              }
            />
          </Show>

          <Show when={activeTab() === "cleanup"}>
            <CleanupView
              leftovers={filteredLeftovers()}
              totalBytes={leftoverTotal()}
              providers={cleanupProviders()}
              inspectorTarget={inspectorTarget()}
              confirmId={confirmLeftover()}
              busy={cleanupBusy()}
              isLeftoverBlocked={leftoverOperationBlocked}
              isActionBlocked={maintenanceOperationBlocked}
              onFocus={(item) => focusInspector({ kind: "leftover", id: item.id })}
              onRequestDelete={setConfirmLeftover}
              onConfirmDelete={(item) => void cleanLeftover(item)}
              onConfirmDeleteAll={(items) => void cleanLeftoverMany(items)}
              onCleaned={() => void loadHistory()}
              onActionFinished={() => {
                setCleanupProgress(null);
                setStoppingCleanup(false);
              }}
            />
          </Show>

          <Show when={activeTab() === "activity"}>
            <ActivityView
              items={filteredActivity()}
              logPath={logPath()}
              inspectorTarget={inspectorTarget()}
              onFocus={(item) => focusInspector({ kind: "activity", id: item.id })}
              onRevealPath={(path) => void revealPath(path)}
            />
          </Show>
        </div>

        <Show when={activeTab() === "apps"}>
          <AppsDock
            subTab={appsSubTab()}
            providerFilter={providerFilter()}
            query={query()}
            wslApps={filteredWslApps()}
            unmanaged={filteredUnmanaged()}
            inspectorTarget={inspectorTarget()}
            learning={learning()}
            busy={busy()}
            selectedKeys={uninstallSelection()}
            allWslSelected={allWslSelected()}
            onToggleWslApp={toggleWslAppSelection}
            onToggleAllWslApps={toggleAllWslApps}
            onFocusUnmanaged={(app) => focusInspector({ kind: "unmanaged", name: app.name })}
            onFindSource={(name) => void openSourceDialog(name)}
          />
        </Show>

        <footer class="action-bar">
          <div class="action-bar-main">
            <div
              class="action-bar-status"
              title={
                logPath()
                  ? t("status.logTooltip", { status: statusText(), path: logPath() ?? "" })
                  : statusText()
              }
            >
              <span
                class={`status-dot${
                  hasError()
                    ? " bad"
                    : busy()
                      ? " busy"
                      : updates().length > 0
                        ? " accent"
                        : ""
                }`}
              />
              <Show
                when={
                  phase() === "installing" ||
                  cleanupProgress() !== null ||
                  uninstalling() !== null ||
                  uninstallingBatch() !== null
                }
              >
                <span class="spinner" aria-hidden="true">
                  <LoaderCircle class="icon-svg" />
                </span>
              </Show>
              <Show
                when={cleanupProgress()}
                fallback={
                  <Show
                    when={phase() === "installing" && progress()}
                    fallback={<span class="status-text">{statusText()}</span>}
                  >
                    {(current) => (
                      <span class="status-install">
                        <span class="status-progress">
                          {current().done + 1}/{current().total}
                        </span>
                        <span class="status-text status-name">{current().name}</span>
                        <span class="status-stage">{installStageLabel()}</span>
                      </span>
                    )}
                  </Show>
                }
              >
                {(task) => (
                  <span class="status-install">
                    <Show when={task().total != null && (task().total ?? 0) > 0}>
                      <span class="status-progress">
                        {Math.min(
                          task().done + (task().kind === "leftovers" ? 1 : 0),
                          task().total ?? 0,
                        )}
                        /{task().total}
                      </span>
                    </Show>
                    <span class="status-text status-name">{cleanupTitle(task())}</span>
                    <span class="status-stage">
                      {task().current ?? t("cleanup.cleaning")}
                    </span>
                  </span>
                )}
              </Show>
            </div>

            <Show
              when={
                (phase() === "installing" && progress()) ||
                cleanupProgress() !== null
              }
            >
              <div class="install-bar-progress">
                <div class="progress-track">
                  <span
                    class={`progress-fill${
                      cleanupProgress() && cleanupPercent(cleanupProgress()!) === null
                        ? " indeterminate"
                        : ""
                    }`}
                    style={{
                      width: cleanupProgress()
                        ? `${cleanupPercent(cleanupProgress()!) ?? 35}%`
                        : `${Math.round(installProgressFraction(progress()!, installStage()) * 100)}%`,
                    }}
                  />
                </div>
              </div>
            </Show>
          </div>

          <Show when={cleanupProgress()?.cancellable}>
            <button
              class="btn btn-danger"
              type="button"
              disabled={stoppingCleanup()}
              onClick={() => void stopCleanup()}
            >
              {stoppingCleanup() ? t("action.stopping") : t("action.stop")}
            </button>
          </Show>

          <Show when={activeTab() === "updates" || activeTab() === "system"}>
            <Show when={activeTab() === "updates" && selectedApplicationCount() > 0}>
              <button
                class="btn btn-danger"
                type="button"
                disabled={selectedUpdatesUninstallBlocked()}
                title={selectedUpdatesUninstallBlocked() ? t("operation.blocked") : undefined}
                onClick={() => uninstallSelectedUpdates()}
              >
                {t("action.uninstallCount", { count: selectedApplicationCount() })}
              </button>
            </Show>
            <span
              class={`install-action${phase() === "installing" ? " installing" : ""}${
                stoppingInstall() ? " stopping" : ""
              }`}
            >
              <button
                class="btn btn-primary install-button"
                type="button"
                disabled={busy() || selectedCount() === 0}
                onClick={() => void installSelected()}
              >
                {phase() === "installing"
                  ? t("action.installing")
                  : selectedCount() > 0
                    ? t("action.updateCount", { count: selectedCount() })
                    : t("action.update")}
              </button>
              <Show when={phase() === "installing"}>
                <button
                  class="btn btn-danger install-stop"
                  type="button"
                  disabled={stoppingInstall()}
                  aria-label={t("action.stop")}
                  title={t("action.stop")}
                  onClick={() => void stopInstall()}
                >
                  {stoppingInstall() ? t("action.stopping") : t("action.stop")}
                </button>
              </Show>
            </span>
          </Show>

          <Show when={activeTab() === "apps" && selectedAppKeys().length > 0}>
            <button
              class="btn btn-danger"
              type="button"
              disabled={selectedAppsUninstallBlocked()}
              title={selectedAppsUninstallBlocked() ? t("operation.blocked") : undefined}
              onClick={() => uninstallSelectedApps()}
            >
              {t("action.uninstallCount", { count: selectedAppKeys().length })}
            </button>
          </Show>
        </footer>
      </main>

      <Inspector
        resolved={resolvedInspector()}
        openMobile={inspectorMobileOpen()}
        onCloseMobile={() => setInspectorMobileOpen(false)}
        busy={busy()}
        uninstallBlocked={inspectorUninstallBlocked()}
        cleanBlocked={inspectorCleanBlocked()}
        learning={learning()}
        updatesCount={updates().length}
        upToDateCount={upToDate().length}
        unmanagedCount={unmanaged().length}
        leftoversCount={leftovers().length}
        leftoverBytes={leftoverTotal()}
        providers={updateProviders()}
        onInstallOne={(update) => void installKeys([keyOf(update)])}
        onSkip={(update) => void skipUpdate(update)}
        onRestoreSkipped={(update) => void restoreSkipped(update)}
        onUninstallKey={(key, name) => void openUninstallPlan(key, name)}
        onFindSource={(name) => void openSourceDialog(name)}
        onCleanLeftover={(item) => void cleanLeftover(item)}
        onRevealPath={(path) => void revealPath(path)}
        onOpenUrl={(url) => void openExternalUrl(url)}
      />

      <WslProgressDialog
        open={wslDetailsOpen()}
        checking={wslChecking()}
        progress={wslProgress()}
        stages={wslStages()}
        error={wslError()}
        onClose={() => setWslDetailsOpen(false)}
      />

      <SettingsDialog
        open={settingsOpen()}
        theme={theme()}
        onThemeChange={updateTheme}
        iconColor={iconColor()}
        onIconColorChange={updateIconColor}
        language={languagePreference()}
        onLanguageChange={setLanguagePreference}
        githubStatus={githubStatus()}
        githubError={githubError()}
        githubBusy={githubBusy()}
        githubLogin={githubLogin()}
        githubTokenInput={githubTokenInput()}
        githubTokenOpen={githubTokenOpen()}
        onTokenInput={setGithubTokenInput}
        onToggleTokenOpen={() => setGithubTokenOpen((open) => !open)}
        onStartLogin={() => void startGithubLogin()}
        onCancelLogin={() => void cancelGithubLogin()}
        onOpenBrowser={(url) => void invokeGithub("github_open_browser", { url })}
        onSaveToken={() => void saveGithubToken()}
        onLogout={() => void logoutGithub()}
        syncInfo={syncInfo()}
        syncBusy={syncBusy()}
        syncMessage={syncMessage()}
        syncConflicts={syncConflicts()}
        syncConfirmDelete={syncConfirmDelete()}
        gistInput={gistInput()}
        gists={gists()}
        touchId={touchIdStatus()}
        touchIdBusy={touchIdBusy()}
        touchIdError={touchIdError()}
        onEnableTouchId={() => void enableTouchId()}
        onOpenFullDiskAccess={() => void invoke("open_full_disk_access_settings")}
        onGistInput={setGistInput}
        onRefreshGists={() => void loadGists()}
        onUseGist={(id) =>
          void syncWithGist("github_sync_link", { profilePath: null, gistId: id })
        }
        onEnableSync={() => void syncWithGist("github_sync_enable", { profilePath: null })}
        onLinkGist={() =>
          void syncWithGist("github_sync_link", { profilePath: null, gistId: gistInput() })
        }
        onSyncNow={() => void syncWithGist("github_sync_now", { profilePath: null })}
        onResolveConflicts={(picks) => void resolveSyncConflicts(picks)}
        onDisconnectSync={() => void disconnectSync()}
        onRequestDeleteSync={setSyncConfirmDelete}
        onDeleteSync={() => void deleteSync()}
        selfUpdate={selfUpdate()}
        selfUpdateBusy={selfUpdateBusy()}
        selfUpdateMessage={selfUpdateMessage()}
        selfUpdateError={selfUpdateError()}
        selfUpdateProgress={selfUpdateProgress()}
        onCheckSelfUpdate={() => void checkSelfUpdate()}
        onInstallSelfUpdate={() => void installSelfUpdate()}
        cliUpdate={cliUpdate()}
        cliUpdateBusy={cliUpdateBusy()}
        cliUpdateMessage={cliUpdateMessage()}
        cliUpdateError={cliUpdateError()}
        cliUpdateProgress={cliUpdateProgress()}
        onCheckCliUpdate={() => void checkCliUpdate()}
        onInstallCliUpdate={() => void installCliUpdate()}
        onClose={() => setSettingsOpen(false)}
      />

      <DoctorDialog
        open={doctorOpen()}
        checks={doctorChecks()}
        fixing={doctorFixing()}
        fixReport={doctorFixReport()}
        fixError={doctorFixError()}
        onFixAll={() => void fixDoctorAll()}
        onOpenSettings={() => {
          setDoctorOpen(false);
          openSettings();
        }}
        onRefresh={() => void loadDoctor()}
        onClose={() => {
          setDoctorOpen(false);
          setDoctorFixReport(null);
          setDoctorFixError(null);
        }}
      />

      <SourceDialog
        state={sourceDialog()}
        previewLoading={sourcePreviewLoading()}
        adding={sourceAdding()}
        onManualUrlChange={(manualUrl) =>
          setSourceDialog((previous) => ({ ...previous, manualUrl }))
        }
        onPreviewManual={() => void previewSource(sourceDialog().manualUrl)}
        onSelectPackage={selectPackageCandidate}
        onSelectCandidate={selectSourceCandidate}
        onAssetChange={(asset) => setSourceDialog((previous) => ({ ...previous, asset }))}
        onAdd={() => void addSource()}
        onClose={closeSourceDialog}
      />

      <UninstallDialog
        pending={pendingPlan()}
        selectedIds={planSelected()}
        busy={pendingUninstallBlocked()}
        onToggleItem={togglePlanItem}
        onToggleAll={toggleAllPlanItems}
        onConfirm={(plan, key) => void confirmUninstall(plan, key)}
        onClose={closeUninstallPlan}
      />

      <BatchUninstallDialog
        pending={pendingBatchPlan()}
        selections={batchPlanSelections()}
        busy={pendingBatchUninstallBlocked()}
        onToggleItem={toggleBatchPlanItem}
        onToggleAll={toggleAllBatchPlanItems}
        onConfirm={() => void confirmBatchUninstall()}
        onClose={closeBatchUninstall}
      />
    </div>
  );
}

export default App;
