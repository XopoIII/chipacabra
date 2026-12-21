export type ThemeMode = "system" | "dark" | "light";

export type NavTab = "updates" | "apps" | "cleanup" | "activity";

export type AppsSubTab = "all" | "upToDate" | "unmanaged";

export type GroupMode = "flat" | "provider";

export type Phase = "checking" | "ready" | "installing";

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

export type LeftoverKind =
  | "orphanedApp"
  | "brokenShortcut"
  | "wslResidualConfig"
  | "wslOrphanedPackage"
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
  errors: string[];
  leftovers?: LeftoverView[];
  unmanaged?: UnmanagedView[];
  syncError?: string | null;
  checkId?: number;
  wslPending?: boolean;
};

export type CheckProgress = {
  label: string;
  percent: number;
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

export type InstallResult = {
  package: string;
  name: string;
  key: string;
  ok: boolean;
  error: string | null;
  blockers?: BlockerView[];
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
  size: number;
  risky: boolean;
  enabled: boolean;
  requiresAdmin: boolean;
  note: string | null;
};

export type UninstallPlan = {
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

export type Activity = {
  id: number;
  name: string;
  ok: boolean;
  detail: string;
  tooltip: string;
  timestamp?: number;
};

export type HistoryEntry = {
  timestamp: number;
  action: string;
  name: string;
  package?: string | null;
  ok: boolean;
  detail: string;
};

export type DoctorCheck = {
  id: string;
  label: string;
  status: string;
  detail: string;
};

export type DoctorFixReport = {
  fixed: string[];
  manual: string[];
  failed: string[];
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

export type Uninstalling = { key: string; name: string };

export type InspectorTarget =
  | { kind: "update"; key: string }
  | { kind: "skipped"; key: string }
  | { kind: "upToDate"; key: string }
  | { kind: "unmanaged"; name: string }
  | { kind: "leftover"; id: string }
  | { kind: "activity"; id: number };
