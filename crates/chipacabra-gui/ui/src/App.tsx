import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import type {
  Activity,
  AppsSubTab,
  BlockedUpdate,
  CheckProgress,
  CheckView,
  DeviceLogin,
  DoctorCheck,
  DoctorFixReport,
  GistSyncReport,
  GithubStatus,
  GroupMode,
  HistoryEntry,
  InspectorTarget,
  InstallProgress,
  InstallResult,
  InstallSummary,
  LearnAppResult,
  LeftoverSummary,
  LeftoverView,
  NavTab,
  PackageCandidate,
  Phase,
  ProviderGroup,
  QuarantineEntry,
  RepoPreview,
  SourceCandidate,
  SourceDialogState,
  SyncInfo,
  ThemeMode,
  UndoReport,
  UninstallPlan,
  UninstallSummary,
  Uninstalling,
  UnmanagedView,
  UpToDateView,
  UpdateView,
  WslCheckProgress,
  WslGroup,
} from "./types";
import {
  CLOSED_SOURCE_DIALOG,
  applyTheme,
  displayVersion,
  formatInstallResultDetail,
  formatLeftoverTooltip,
  formatUninstallTooltip,
  formatWarningDetail,
  keyOf,
  mergeBy,
  packageKey,
  plural,
  readStoredTheme,
  upToDateEntry,
  upToDateKeyOf,
} from "./utils";
import { ActivityView } from "./components/ActivityView";
import { AppsView } from "./components/AppsView";
import { CleanupView } from "./components/CleanupView";
import {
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

function App() {
  const initialTheme = readStoredTheme();
  const [theme, setTheme] = createSignal<ThemeMode>(initialTheme);
  applyTheme(initialTheme);

  const [activeTab, setActiveTab] = createSignal<NavTab>("updates");
  const [appsSubTab, setAppsSubTab] = createSignal<AppsSubTab>("all");
  const [groupMode, setGroupMode] = createSignal<GroupMode>("flat");
  const [collapsedProviders, setCollapsedProviders] = createSignal<Set<string>>(new Set());

  const [updates, setUpdates] = createSignal<UpdateView[]>([]);
  const [skipped, setSkipped] = createSignal<UpdateView[]>([]);
  const [upToDate, setUpToDate] = createSignal<UpToDateView[]>([]);
  const [unmanaged, setUnmanaged] = createSignal<UnmanagedView[]>([]);
  const [leftovers, setLeftovers] = createSignal<LeftoverView[]>([]);
  const [errors, setErrors] = createSignal<string[]>([]);

  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [inspectorTarget, setInspectorTarget] = createSignal<InspectorTarget | null>(null);
  const [inspectorMobileOpen, setInspectorMobileOpen] = createSignal(false);

  const [query, setQuery] = createSignal("");
  const [providerFilter, setProviderFilter] = createSignal<string | null>(null);
  const [filterOpen, setFilterOpen] = createSignal(false);

  const [phase, setPhase] = createSignal<Phase>("checking");
  const [checkProgress, setCheckProgress] = createSignal<CheckProgress>({
    label: "Preparing check",
    percent: 0,
  });
  const [checkStages, setCheckStages] = createSignal<CheckProgress[]>([]);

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
  const [syncError, setSyncError] = createSignal<string | null>(null);
  const [blocked, setBlocked] = createSignal<BlockedUpdate[]>([]);

  const [skippingKey, setSkippingKey] = createSignal<string | null>(null);
  const [restoringKey, setRestoringKey] = createSignal<string | null>(null);
  const [confirmLeftover, setConfirmLeftover] = createSignal<string | null>(null);
  const [cleaningLeftover, setCleaningLeftover] = createSignal<string | null>(null);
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

  const leftoverTotal = createMemo(() =>
    leftovers().reduce((total, item) => total + (item.sizeBytes ?? 0), 0),
  );

  const updateProviders = createMemo(() => {
    const counts = new Map<string, number>();
    for (const update of updates()) {
      counts.set(update.provider, (counts.get(update.provider) ?? 0) + 1);
    }
    return [...counts.entries()].sort(([left], [right]) => left.localeCompare(right));
  });

  const appProviders = createMemo(() => {
    const counts = new Map<string, number>();
    for (const app of upToDate()) {
      counts.set(app.provider, (counts.get(app.provider) ?? 0) + 1);
    }
    return [...counts.entries()].sort(([left], [right]) => left.localeCompare(right));
  });

  const activeProviders = createMemo(() =>
    activeTab() === "apps" ? appProviders() : updateProviders(),
  );

  const filteredUpdates = createMemo(() => {
    const needle = query().trim().toLowerCase();
    const provider = providerFilter();
    return updates().filter((update) => {
      if (provider !== null && update.provider !== provider) return false;
      if (!needle) return true;
      return [
        update.name,
        update.package,
        update.provider,
        update.publisher ?? "",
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
    return upToDate().filter((app) => {
      if (provider !== null && app.provider !== provider) return false;
      if (!needle) return true;
      return [app.name, app.provider, app.source ?? "", app.publisher ?? "", app.version ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    });
  });

  const filteredUnmanaged = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (providerFilter() !== null) return [];
    if (!needle) return unmanaged();
    return unmanaged().filter((app) =>
      [app.name, app.reason, app.publisher ?? "", app.version ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  });

  const filteredLeftovers = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return leftovers();
    return leftovers().filter((item) =>
      [item.name, item.detail, item.reason ?? "", item.path ?? "", item.kind]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  });

  const filteredActivity = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return activity();
    return activity().filter((item) =>
      [item.name, item.detail, item.tooltip].join(" ").toLowerCase().includes(needle),
    );
  });

  const selectedCount = createMemo(
    () => updates().filter((update) => !update.wslDistro && selected().has(keyOf(update))).length,
  );

  const allVisibleSelected = createMemo(() => {
    const visible = hostFiltered();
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

  const toolbarInfo = createMemo(() => {
    switch (activeTab()) {
      case "updates": {
        const wslCount = updates().filter((item) => item.wslDistro).length;
        const parts = [`${updates().length} available`];
        if (wslCount > 0) parts.push(`${wslCount} in WSL`);
        if (skipped().length > 0) parts.push(`${skipped().length} skipped`);
        return { title: "Updates", meta: parts.join(" · ") };
      }
      case "apps":
        return {
          title: "Applications",
          meta: `${upToDate().length} up to date · ${unmanaged().length} without source`,
        };
      case "cleanup":
        return {
          title: "Cleanup",
          meta: `${plural(leftovers().length, "leftover")} detected`,
        };
      case "activity":
        return {
          title: "Activity",
          meta: `${plural(activity().length, "recent operation")}`,
        };
    }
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
    if (wslChecking() && updates().length === 0 && skipped().length === 0) {
      return "Checking WSL2 packages";
    }
    const count = updates().length;
    if (count === 0) {
      const stale = leftovers().length;
      if (stale > 0) return `${plural(stale, "leftover")} can be cleaned`;
      if (skipped().length > 0) return `${plural(skipped().length, "skipped update")}`;
      return "Everything is up to date";
    }
    return `${plural(count, "update")} available`;
  });

  function updateTheme(mode: ThemeMode) {
    setTheme(mode);
    applyTheme(mode);
  }

  function selectTab(tab: NavTab) {
    setActiveTab(tab);
    setProviderFilter(null);
    setFilterOpen(false);
    setQuery("");
    if (tab === "updates") {
      const first = updates()[0];
      setInspectorTarget(first ? { kind: "update", key: keyOf(first) } : null);
    } else if (tab === "apps") {
      const firstManaged = upToDate()[0];
      const firstUnmanaged = unmanaged()[0];
      setInspectorTarget(
        firstManaged
          ? { kind: "upToDate", key: upToDateKeyOf(firstManaged) }
          : firstUnmanaged
            ? { kind: "unmanaged", name: firstUnmanaged.name }
            : null,
      );
    } else if (tab === "cleanup") {
      const first = leftovers()[0];
      setInspectorTarget(first ? { kind: "leftover", id: first.id } : null);
    } else {
      const first = activity()[0];
      setInspectorTarget(first ? { kind: "activity", id: first.id } : null);
    }
  }

  function focusInspector(target: InspectorTarget) {
    setInspectorTarget(target);
    setInspectorMobileOpen(true);
  }

  function pushActivity(item: Omit<Activity, "id">) {
    setActivity((previous) => [{ id: nextActivityId++, ...item }, ...previous].slice(0, 12));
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
      setUpdates((previous) => mergeBy(previous, result.updates, keyOf));
      setSkipped((previous) => mergeBy(previous, result.skipped ?? [], keyOf));
      setUpToDate((previous) => mergeBy(previous, result.upToDate ?? [], (item) => item.name));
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
    setCheckStages([]);
    setWslChecking(false);
    setWslCheckId(null);
    setWslProgress({ label: "Preparing WSL2 check", percent: 0 });
    setWslStages([]);
    setWslDetailsOpen(false);
    setWslError(null);
    setCheckError(null);
    setProgress(null);
    setConfirmLeftover(null);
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
      if (
        providerFilter() !== null &&
        !result.updates.some((update) => update.provider === providerFilter())
      ) {
        setProviderFilter(null);
      }
      const available = new Set(result.updates.map(keyOf));
      setSelected((previous) => new Set([...previous].filter((key) => available.has(key))));
      if (activeTab() === "updates" && result.updates.length > 0) {
        setInspectorTarget({ kind: "update", key: keyOf(result.updates[0]!) });
      }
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
      pushActivity({
        name: summary.name,
        ok: true,
        detail: formatWarningDetail("Cleaned up", summary.warnings),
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
      setUpdates((previous) => mergeBy(previous, [restored], keyOf));
      setInspectorTarget({ kind: "update", key: keyOf(restored) });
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
        .slice(0, 12)
        .map((entry) => ({
          id: nextActivityId++,
          name: entry.name,
          ok: entry.ok,
          detail: `${entry.action} · ${entry.detail}`,
          tooltip: `${entry.action} ${entry.name}${entry.package ? ` (${entry.package})` : ""}: ${entry.detail}`,
          timestamp: entry.timestamp,
        }));
      setActivity((previous) => (previous.length > 0 ? previous : items));
    } catch {
      // History is optional.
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
        detail: `Restored ${report.restoredPaths.length} path(s)`,
        tooltip:
          [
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
        void runCheck(true);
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
      void invokeGithub("github_open_browser", { url: login.verificationUri });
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
      setSyncMessage(
        `${report.added} added, ${report.updated} updated, ${report.removed} removed, ${report.rules} rules`,
      );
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
            ? `GitHub search failed: ${String(githubResult.reason)}`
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
        : `GitHub ${result.repo}`;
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

  async function openUninstallPlan(key: string, name: string) {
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
        detail: formatWarningDetail("Uninstalled", summary.warnings),
        tooltip: formatUninstallTooltip(count, summary.command, summary.warnings),
      });
      removeUpdates((update) => keyOf(update) === key);
      setSkipped((previous) => previous.filter((update) => keyOf(update) !== key));
      setUpToDate((previous) => previous.filter((app) => upToDateKeyOf(app) !== key));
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

  function toggleCheck(update: UpdateView) {
    if (busy()) return;
    const key = keyOf(update);
    setSelected((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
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
        name: "Reveal path",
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
        name: "Open link",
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
      selectTab("apps");
    } else if (event.key === "3") {
      selectTab("cleanup");
    } else if (event.key === "4") {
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

  onCleanup(() => {
    disposed = true;
    document.removeEventListener("keydown", handleKeyDown);
    for (const unlisten of unlisteners) unlisten();
  });

  queueMicrotask(() => {
    void loadHistory();
    void loadDoctor();
    void loadQuarantine();
    void runCheck();
  });

  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
  const hasError = () =>
    Boolean(checkError() || installError() || uninstallError() || leftoverError());

  return (
    <div class={`window${isMac ? " mac" : ""}`}>
      <Show when={isMac}>
        <div class="rail-drag" data-tauri-drag-region />
      </Show>

      <Sidebar
        activeTab={activeTab()}
        onSelectTab={selectTab}
        updatesCount={updates().length}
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
                        class="btn btn-sm"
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
            <details class="notice-details">
              <summary>
                <span class="notice-icon">
                  <TriangleAlert class="icon-svg" aria-hidden="true" />
                </span>
                <span>
                  {errors().length === 1
                    ? "One provider reported an error"
                    : `${errors().length} providers reported errors`}
                </span>
              </summary>
              <ul class="notice-list">
                <For each={errors()}>{(error) => <li>{error}</li>}</For>
              </ul>
            </details>
          </Show>

          <Show when={syncError()}>
            {(message) => (
              <div class="notice warning">
                <span class="notice-icon">
                  <TriangleAlert class="icon-svg" aria-hidden="true" />
                </span>
                <span class="notice-body">
                  <span class="notice-title">Profile sync failed</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={activeTab() === "updates"}>
            <UpdatesView
              phase={phase()}
              checkProgress={checkProgress()}
              checkStages={checkStages()}
              wslChecking={wslChecking()}
              updates={updates()}
              hostFiltered={hostFiltered()}
              providerGroups={providerGroups()}
              groupMode={groupMode()}
              collapsedProviders={collapsedProviders()}
              onToggleProviderGroup={toggleProviderGroup}
              wslGroups={wslGroups()}
              expandedDistros={expandedDistros()}
              onToggleDistro={toggleDistro}
              onInstallWslGroup={installWslGroup}
              skipped={skipped()}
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
              totalUpToDate={upToDate().length}
              totalUnmanaged={unmanaged().length}
              inspectorTarget={inspectorTarget()}
              learning={learning()}
              busy={busy()}
              onFocusUpToDate={(app) =>
                focusInspector({ kind: "upToDate", key: upToDateKeyOf(app) })
              }
              onFocusUnmanaged={(app) => focusInspector({ kind: "unmanaged", name: app.name })}
              onFindSource={(name) => void openSourceDialog(name)}
            />
          </Show>

          <Show when={activeTab() === "cleanup"}>
            <CleanupView
              leftovers={filteredLeftovers()}
              totalBytes={leftoverTotal()}
              inspectorTarget={inspectorTarget()}
              confirmId={confirmLeftover()}
              busy={busy()}
              onFocus={(item) => focusInspector({ kind: "leftover", id: item.id })}
              onRequestDelete={setConfirmLeftover}
              onConfirmDelete={(item) => void cleanLeftover(item)}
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

        <footer class="action-bar">
          <span
            class="action-bar-status"
            title={logPath() ? `${statusText()}\nLog: ${logPath()}` : statusText()}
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
            <Show when={phase() === "installing" || uninstalling() !== null}>
              <span class="spinner" aria-hidden="true">
                <LoaderCircle class="icon-svg" />
              </span>
            </Show>
            <span class="status-text">{statusText()}</span>
          </span>

          <Show when={phase() === "installing" && progress()}>
            {(current) => (
              <div class="install-bar-progress">
                <div class="progress-track">
                  <span
                    class="progress-fill"
                    style={{
                      width: `${Math.round(((current().done + 1) / Math.max(current().total, 1)) * 100)}%`,
                    }}
                  />
                </div>
              </div>
            )}
          </Show>

          <Show when={activeTab() === "updates"}>
            <button
              class="btn btn-primary"
              type="button"
              disabled={busy() || selectedCount() === 0}
              onClick={() => void installSelected()}
            >
              {phase() === "installing"
                ? "Installing…"
                : `Update${selectedCount() > 0 ? ` ${selectedCount()}` : ""}`}
            </button>
          </Show>
        </footer>
      </main>

      <Inspector
        resolved={resolvedInspector()}
        openMobile={inspectorMobileOpen()}
        onCloseMobile={() => setInspectorMobileOpen(false)}
        busy={busy()}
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
        syncConfirmDelete={syncConfirmDelete()}
        gistInput={gistInput()}
        onGistInput={setGistInput}
        onEnableSync={() => void syncWithGist("github_sync_enable", { profilePath: null })}
        onLinkGist={() =>
          void syncWithGist("github_sync_link", { profilePath: null, gistId: gistInput() })
        }
        onSyncNow={() => void syncWithGist("github_sync_now", { profilePath: null })}
        onDisconnectSync={() => void disconnectSync()}
        onRequestDeleteSync={setSyncConfirmDelete}
        onDeleteSync={() => void deleteSync()}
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
        busy={busy()}
        onToggleItem={togglePlanItem}
        onToggleAll={toggleAllPlanItems}
        onConfirm={(plan, key) => void confirmUninstall(plan, key)}
        onClose={closeUninstallPlan}
      />
    </div>
  );
}

export default App;
