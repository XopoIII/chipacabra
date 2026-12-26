import type { TextMessage } from "./i18n";

export type { TextMessage } from "./i18n";

/** A plain string or a structured backend message translated by the UI. */
export type LocalizedText = string | TextMessage;

export type ThemeMode = "system" | "dark" | "light";

export type IconColor = "auto" | "mint" | "coral" | "blue";

export type NavTab = "updates" | "system" | "apps" | "cleanup" | "activity";

/** Whether an update targets an application or the operating system. */
export type UpdateOrigin = "application" | "system";

export type AppsSubTab = "all" | "upToDate" | "wsl" | "unmanaged";

export type GroupMode = "flat" | "provider";

export type Phase = "checking" | "ready" | "installing";

export type ActiveOperation = {
  id: string;
  kind: string;
  label: string;
  keys: string[];
  identities: string[];
  paths: string[];
  providers: string[];
  global: boolean;
};

export type UpdateView = {
  package: string;
  provider: string;
  source?: string | null;
  name: string;
  publisher?: string | null;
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
  installPath?: string | null;
  executablePath?: string | null;
  bundleId?: string | null;
  installSource?: string | null;
  installerVersion?: string | null;
  executableVersion?: string | null;
  origin?: UpdateOrigin;
};

export type UpToDateView = {
  key?: string;
  name: string;
  publisher?: string | null;
  version: string | null;
  provider: string;
  source?: string | null;
  icon?: string | null;
  installPath?: string | null;
  executablePath?: string | null;
  bundleId?: string | null;
  installSource?: string | null;
};

export type WslAppView = {
  key: string;
  name: string;
  package: string;
  distro: string;
  manager: string;
  target?: string | null;
  version: string | null;
  available?: string | null;
};

export type LeftoverKind =
  | "orphanedApp"
  | "brokenShortcut"
  | "wslResidualConfig"
  | "wslOrphanedPackage"
  | "linuxResidualConfig"
  | "linuxOrphanedPackage"
  | "orphanedAutostart"
  | "orphanedData";

export type LeftoverView = {
  id: string;
  kind: LeftoverKind;
  name: string;
  detail: string;
  path?: string | null;
  reason?: string | null;
  sizeBytes?: number | null;
  risk?: string | null;
  detailMessage?: TextMessage;
  reasonMessage?: TextMessage;
};

export type MaintenancePath = {
  path: string;
  sizeBytes: number;
};

export type MaintenanceAction = {
  id: string;
  provider: string;
  target?: string | null;
  kind: string;
  titleKey: string;
  descriptionKey: string;
  command: string | null;
  paths: string[];
  pathDetails?: MaintenancePath[];
  sizeBytes: number | null;
  requiresAdmin: boolean;
};

export type MaintenanceOutcome = {
  provider: string;
  actionId: string;
  removedItems: number;
  freedBytes: number | null;
  output: string | null;
  warnings: string[];
  cancelled?: boolean;
};

export type CleanupProgress = {
  kind: "maintenance" | "leftovers" | string;
  label: string;
  provider?: string | null;
  actionId?: string | null;
  current?: string | null;
  done: number;
  total: number | null;
  bytes?: number | null;
  cancellable: boolean;
};

export type LeftoverBatchResult = {
  id: string;
  name: string;
  ok: boolean;
  summary?: LeftoverSummary | null;
  error?: string | null;
};

export type LeftoverBatchSummary = {
  results: LeftoverBatchResult[];
  cancelled: boolean;
};

export type QuarantineEntry = {
  id: string;
  createdAt: number;
  label: string;
  items: unknown[];
};

export type UndoReport = {
  id: string;
  restoredPaths: string[];
  restoredRegistryKeys: string[];
  warnings: string[];
};

export type LeftoverSummary = {
  name: string;
  removed: string[];
  notes?: string[];
  warnings: string[];
  logPath?: string | null;
};

export type UnmanagedView = {
  name: string;
  reason: string;
  reasonMessage?: TextMessage;
  version?: string | null;
  publisher?: string | null;
  installPath?: string | null;
  icon?: string | null;
};

export type SourceCandidate = {
  fullName: string;
  description?: string | null;
  stars: number;
  language?: string | null;
  pushedAt?: string | null;
  archived: boolean;
  fork: boolean;
  htmlUrl?: string | null;
};

export type RepoPreview = {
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

export type LearnAppResult = {
  repo: string;
  update: UpdateView | null;
  skipped?: UpdateView | null;
  upToDate?: UpToDateView | null;
  checkError?: string | null;
};

export type PackageCandidate = {
  name: string;
  id: string;
  version?: string | null;
  source: string;
};

export type SourceDialogState = {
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

export type CheckView = {
  updates: UpdateView[];
  skipped?: UpdateView[];
  upToDate?: UpToDateView[];
  errors: LocalizedText[];
  leftovers?: LeftoverView[];
  unmanaged?: UnmanagedView[];
  wslApps?: WslAppView[];
  syncError?: string | TextMessage | null;
  checkId?: number;
  wslPending?: boolean;
};

export type CheckProgress = {
  label: string;
  percent: number;
  message?: TextMessage;
};

export type WslCheckProgress = CheckProgress & {
  checkId: number;
};

export type InstallProgress = {
  done: number;
  total: number;
  name: string;
  package: string;
  key: string;
};

export type InstallStageEvent = {
  done: number;
  total: number;
  name: string;
  package: string;
  key: string;
  stage: string;
  downloaded: number | null;
  totalBytes: number | null;
  bytesPerSecond: number | null;
  detail?: string | null;
};

export type InstallResult = {
  package: string;
  name: string;
  key: string;
  ok: boolean;
  error: string | null;
  blockers?: BlockerView[];
  elapsedMs?: number;
};

export type BatchPlanItem = {
  key: string;
  plan: UninstallPlan;
};

export type BatchUninstallSelection = {
  key: string;
  selected: string[];
};

export type UninstallBatchProgress = {
  done: number;
  total: number;
  key: string;
  name: string;
  package: string;
};

export type UninstallBatchResult = {
  key: string;
  name: string;
  ok: boolean;
  error: string | null;
  summary: UninstallSummary | null;
};

export type UninstallBatchSummary = {
  succeeded: number;
  failed: number;
  logPath: string | null;
};

export type BlockerView = {
  name: string;
  pid: number;
};

export type BlockedUpdate = {
  key: string;
  name: string;
  blockers: BlockerView[];
  closeError: string | null;
};

export type FailedUpdate = {
  key: string;
  name: string;
  error: string;
};

export type TouchIdStatus = {
  available: boolean;
  enabled: boolean;
};

export type WslGroup = {
  distro: string;
  updates: UpdateView[];
};

export type ProviderGroup = {
  provider: string;
  updates: UpdateView[];
};

export type InstallSummary = {
  succeeded: number;
  failed: number;
  logPath: string | null;
  cancelled?: boolean;
};

export type ActiveInstallSnapshot = {
  progress: InstallProgress;
  stage: InstallStageEvent | null;
  logPath: string | null;
};

export type InstallBatchFinished = {
  succeeded: number;
  failed: number;
  logPath: string | null;
};

export type UninstallSummary = {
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

export type LeftoverItem = {
  id: string;
  path: string | null;
  kind: string;
  label: string;
  labelMessage?: TextMessage;
  size: number;
  risky: boolean;
  enabled: boolean;
  requiresAdmin: boolean;
  note: string | null;
  noteMessage?: TextMessage;
};

export type UninstallPlan = {
  name: string;
  bundleId: string | null;
  bundlePath: string | null;
  method: string;
  methodMessage?: TextMessage;
  command: string | null;
  items: LeftoverItem[];
  adminRequired: boolean;
  notes: string[];
  noteMessages?: TextMessage[];
  autoCleanup?: boolean;
};

export type Activity = {
  id: number;
  name: string;
  ok: boolean;
  detail: LocalizedText;
  tooltip: LocalizedText;
  timestamp?: number;
  /** Original history row used to re-render its text when the language changes. */
  history?: HistoryEntry;
};

export type HistoryEntry = {
  timestamp: number;
  action: string;
  name: string;
  package?: string | null;
  ok: boolean;
  detail: string;
  detailMessage?: TextMessage;
};

export type DoctorCheck = {
  id: string;
  label: string;
  labelMessage?: TextMessage;
  status: string;
  detail: string;
  detailMessage?: TextMessage;
};

export type DoctorFixReport = {
  fixed: string[];
  fixedMessages?: TextMessage[];
  manual: string[];
  manualMessages?: TextMessage[];
  failed: string[];
  failedMessages?: TextMessage[];
  shouldRecheck: boolean;
  openSettings: boolean;
  checks: DoctorCheck[];
};

export type GithubStatus = {
  authenticated: boolean;
  login?: string | null;
  source?: string | null;
  rateLimit?: number | null;
  remaining?: number | null;
  resetAt?: number | null;
  error?: string | null;
};

export type DeviceLogin = {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
};

export type SyncInfo = {
  gistId?: string | null;
  lastSync?: {
    at: number;
    added: number;
    updated: number;
    removed: number;
    rules: number;
  } | null;
};

export type GistSyncReport = {
  gistId: string;
  created: boolean;
  added: number;
  updated: number;
  removed: number;
  rules: number;
};

export type SyncConflict = {
  name: string;
  provider: string;
  distro?: string | null;
  detail: string;
};

export type ConflictSide = "local" | "remote";

export type ConflictResolution = {
  name: string;
  provider: string;
  distro?: string | null;
  side: ConflictSide;
};

export type SyncOutcome = {
  gistId?: string | null;
  report?: GistSyncReport;
  conflicts?: SyncConflict[];
};

export type ConflictPick = {
  conflict: SyncConflict;
  side: ConflictSide;
};

export type GistSummary = {
  id: string;
  description?: string | null;
  updatedAt?: string | null;
};

export type Uninstalling = { key: string; name: string };

export type InspectorTarget =
  | { kind: "update"; key: string }
  | { kind: "skipped"; key: string }
  | { kind: "upToDate"; key: string }
  | { kind: "unmanaged"; name: string }
  | { kind: "leftover"; id: string }
  | { kind: "activity"; id: number };

export type SelfUpdateInfo = {
  currentVersion: string;
  version: string;
  notes: string | null;
  date: string | null;
};

export type SelfUpdateSource = "app" | "cli";

export type SelfUpdateProgress = {
  downloaded: number;
  total: number | null;
  source?: SelfUpdateSource;
};

export type CliUpdateInfo = {
  currentVersion: string;
  version: string;
  path: string;
};
