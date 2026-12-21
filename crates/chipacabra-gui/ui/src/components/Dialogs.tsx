import { For, Show } from "solid-js";
import Check from "lucide-solid/icons/check";
import CircleHelp from "lucide-solid/icons/circle-question-mark";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import Monitor from "lucide-solid/icons/monitor";
import Moon from "lucide-solid/icons/moon";
import Star from "lucide-solid/icons/star";
import Sun from "lucide-solid/icons/sun";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import type {
  CheckProgress,
  DeviceLogin,
  DoctorCheck,
  DoctorFixReport,
  GithubStatus,
  PackageCandidate,
  SourceCandidate,
  SourceDialogState,
  SyncInfo,
  ThemeMode,
  UninstallPlan,
} from "../types";
import { formatBytes, formatResetTime, packageKey } from "../utils";

export function WslProgressDialog(props: {
  open: boolean;
  checking: boolean;
  progress: CheckProgress;
  stages: CheckProgress[];
  error: string | null;
  onClose: () => void;
}) {
  return (
    <Show when={props.open}>
      <div
        class="modal-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label="WSL2 check progress"
        onClick={(event) => {
          if (event.target === event.currentTarget) props.onClose();
        }}
      >
        <div class="modal-card compact">
          <div class="modal-head">
            <div>
              <div class="modal-title">
                {props.checking
                  ? "Checking WSL2 packages"
                  : props.error
                    ? "WSL2 check failed"
                    : "WSL2 check finished"}
              </div>
              <div class="modal-subtitle">
                Background progress for packages inside WSL2 distributions
              </div>
            </div>
          </div>
          <div class="modal-body">
            <div class="scan-head">
              <span class="scan-stage-label">{props.progress.label}</span>
              <span class="scan-percent">{props.progress.percent}%</span>
            </div>
            <div
              class="progress-track"
              role="progressbar"
              aria-label="WSL2 check progress"
              aria-valuemin="0"
              aria-valuemax="100"
              aria-valuenow={props.progress.percent}
            >
              <span class="progress-fill" style={{ width: `${props.progress.percent}%` }} />
            </div>
            <Show when={props.error}>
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
            <Show when={props.stages.length > 0}>
              <div class="scan-log">
                <For each={props.stages}>
                  {(stage, index) => (
                    <div
                      class={`scan-log-row${
                        props.checking && index() === props.stages.length - 1 ? " active" : ""
                      }`}
                    >
                      <span>{stage.label}</span>
                      <span class="mono">{stage.percent}%</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </div>
          <div class="modal-footer">
            <button class="btn" type="button" onClick={props.onClose}>
              Close
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}

export function SettingsDialog(props: {
  open: boolean;
  theme: ThemeMode;
  onThemeChange: (mode: ThemeMode) => void;
  githubStatus: GithubStatus | null;
  githubError: string | null;
  githubBusy: boolean;
  githubLogin: DeviceLogin | null;
  githubTokenInput: string;
  githubTokenOpen: boolean;
  onTokenInput: (val: string) => void;
  onToggleTokenOpen: () => void;
  onStartLogin: () => void;
  onCancelLogin: () => void;
  onOpenBrowser: (url: string) => void;
  onSaveToken: () => void;
  onLogout: () => void;
  syncInfo: SyncInfo | null;
  syncBusy: boolean;
  syncMessage: string | null;
  syncConfirmDelete: boolean;
  gistInput: string;
  onGistInput: (val: string) => void;
  onEnableSync: () => void;
  onLinkGist: () => void;
  onSyncNow: () => void;
  onDisconnectSync: () => void;
  onRequestDeleteSync: (val: boolean) => void;
  onDeleteSync: () => void;
  onClose: () => void;
}) {
  return (
    <Show when={props.open}>
      <div
        class="modal-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label="Settings"
        onClick={(event) => {
          if (event.target === event.currentTarget) props.onClose();
        }}
      >
        <div class="modal-card">
          <div class="modal-head">
            <div>
              <div class="modal-title">Settings</div>
              <div class="modal-subtitle">Appearance, GitHub account and profile sync</div>
            </div>
          </div>

          <div class="modal-body">
            <section class="settings-card">
              <div class="settings-title">Appearance</div>
              <div class="segmented" role="radiogroup" aria-label="Color theme">
                <For
                  each={[
                    { mode: "system" as const, label: "System" },
                    { mode: "dark" as const, label: "Dark" },
                    { mode: "light" as const, label: "Light" },
                  ]}
                >
                  {(entry) => (
                    <button
                      class={`segment-btn${props.theme === entry.mode ? " active" : ""}`}
                      type="button"
                      role="radio"
                      aria-checked={props.theme === entry.mode ? "true" : "false"}
                      onClick={() => props.onThemeChange(entry.mode)}
                    >
                      <span class="btn-icon">
                        {entry.mode === "system" ? (
                          <Monitor class="icon-svg" aria-hidden="true" />
                        ) : entry.mode === "dark" ? (
                          <Moon class="icon-svg" aria-hidden="true" />
                        ) : (
                          <Sun class="icon-svg" aria-hidden="true" />
                        )}
                      </span>
                      {entry.label}
                    </button>
                  )}
                </For>
              </div>
            </section>

            <section class="settings-card">
              <div class="settings-title">GitHub</div>
              <Show
                when={props.githubStatus}
                fallback={
                  <p class="settings-line muted">
                    {props.githubError ?? "Loading GitHub status…"}
                  </p>
                }
              >
                {(status) => (
                  <Show
                    when={status().authenticated}
                    fallback={
                      <p class="settings-line muted">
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
                      <p class="settings-line muted mono">
                        API quota: {status().remaining}/{status().rateLimit}
                        {formatResetTime(status().resetAt)}
                      </p>
                    </Show>
                  </Show>
                )}
              </Show>

              <Show when={props.githubError}>
                {(err) => (
                  <ul class="settings-error-list">
                    <For each={err().split("\n").filter((line) => line.trim() !== "")}>
                      {(line) => <li>{line}</li>}
                    </For>
                  </ul>
                )}
              </Show>

              <Show when={props.githubLogin}>
                {(login) => (
                  <div class="source-preview">
                    <p class="settings-line">
                      Enter code <strong class="device-code">{login().userCode}</strong> on GitHub
                    </p>
                    <div class="settings-actions">
                      <button
                        class="btn"
                        type="button"
                        onClick={() => props.onOpenBrowser(login().verificationUri)}
                      >
                        Open GitHub
                      </button>
                      <span class="settings-line muted mono">{login().verificationUri}</span>
                    </div>
                  </div>
                )}
              </Show>

              <div class="settings-actions">
                <button
                  class="btn"
                  type="button"
                  disabled={props.githubBusy}
                  onClick={props.onStartLogin}
                >
                  {props.githubBusy ? "Waiting…" : "Sign in with GitHub"}
                </button>
                <button
                  class="btn"
                  type="button"
                  disabled={props.githubBusy}
                  onClick={props.onToggleTokenOpen}
                >
                  Use personal access token
                </button>
                <Show when={props.githubStatus?.authenticated}>
                  <button
                    class="btn btn-ghost"
                    type="button"
                    disabled={props.githubBusy}
                    onClick={props.onLogout}
                  >
                    Sign out
                  </button>
                </Show>
                <Show when={props.githubLogin && props.githubBusy}>
                  <button class="btn btn-ghost" type="button" onClick={props.onCancelLogin}>
                    Cancel login
                  </button>
                </Show>
              </div>

              <Show when={props.githubTokenOpen}>
                <div class="field-row">
                  <input
                    class="text-input"
                    type="password"
                    placeholder="GitHub personal access token"
                    value={props.githubTokenInput}
                    onInput={(event) => props.onTokenInput(event.currentTarget.value)}
                  />
                  <button
                    class="btn"
                    type="button"
                    disabled={props.githubBusy || props.githubTokenInput.trim() === ""}
                    onClick={props.onSaveToken}
                  >
                    Save token
                  </button>
                </div>
              </Show>

              <p class="settings-line muted">
                Tokens are stored in the system keychain and never sync with your profile.
              </p>
            </section>

            <section class="settings-card">
              <div class="settings-title">Sync across machines</div>
              <Show
                when={props.syncInfo?.gistId}
                fallback={
                  <>
                    <p class="settings-line muted">
                      Not enabled. Create or link a private Gist with your profile rules.
                    </p>
                    <div class="settings-actions">
                      <button
                        class="btn"
                        type="button"
                        disabled={props.syncBusy}
                        onClick={props.onEnableSync}
                      >
                        {props.syncBusy ? "Syncing…" : "Enable GitHub sync"}
                      </button>
                    </div>
                    <div class="field-row">
                      <input
                        class="text-input"
                        type="text"
                        placeholder="Existing Gist ID or URL"
                        value={props.gistInput}
                        onInput={(event) => props.onGistInput(event.currentTarget.value)}
                      />
                      <button
                        class="btn"
                        type="button"
                        disabled={props.syncBusy || props.gistInput.trim() === ""}
                        onClick={props.onLinkGist}
                      >
                        Link existing Gist
                      </button>
                    </div>
                  </>
                }
              >
                {(gistId) => (
                  <>
                    <p class="settings-line">
                      Connected Gist: <strong class="mono">{gistId()}</strong>
                    </p>
                    <Show when={props.syncInfo?.lastSync}>
                      {(last) => (
                        <p class="settings-line muted">
                          Last sync {new Date(last().at * 1000).toLocaleString()}: {last().added}{" "}
                          added, {last().updated} updated, {last().removed} removed, {last().rules}{" "}
                          rules
                        </p>
                      )}
                    </Show>
                    <div class="settings-actions">
                      <button
                        class="btn"
                        type="button"
                        disabled={props.syncBusy}
                        onClick={props.onSyncNow}
                      >
                        {props.syncBusy ? "Syncing…" : "Sync now"}
                      </button>
                      <button
                        class="btn"
                        type="button"
                        disabled={props.syncBusy}
                        onClick={props.onDisconnectSync}
                      >
                        Disconnect
                      </button>
                      <Show
                        when={props.syncConfirmDelete}
                        fallback={
                          <button
                            class="btn btn-danger-ghost"
                            type="button"
                            disabled={props.syncBusy}
                            onClick={() => props.onRequestDeleteSync(true)}
                          >
                            Delete Gist
                          </button>
                        }
                      >
                        <button
                          class="btn btn-danger"
                          type="button"
                          disabled={props.syncBusy}
                          onClick={props.onDeleteSync}
                        >
                          Confirm delete
                        </button>
                        <button
                          class="btn btn-ghost"
                          type="button"
                          disabled={props.syncBusy}
                          onClick={() => props.onRequestDeleteSync(false)}
                        >
                          Cancel
                        </button>
                      </Show>
                    </div>
                  </>
                )}
              </Show>
              <Show when={props.syncMessage}>
                {(msg) => <p class="settings-line muted">{msg()}</p>}
              </Show>
            </section>
          </div>

          <div class="modal-footer">
            <button class="btn" type="button" onClick={props.onClose}>
              Close
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}

export function DoctorDialog(props: {
  open: boolean;
  checks: DoctorCheck[];
  fixing: boolean;
  fixReport: DoctorFixReport | null;
  fixError: string | null;
  onFixAll: () => void;
  onOpenSettings: () => void;
  onRefresh: () => void;
  onClose: () => void;
}) {
  const hasIssues = () => props.checks.some((check) => check.status !== "ok");

  return (
    <Show when={props.open}>
      <div
        class="modal-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label="Environment diagnostics"
        onClick={(event) => {
          if (event.target === event.currentTarget) props.onClose();
        }}
      >
        <div class="modal-card compact">
          <div class="modal-head">
            <div>
              <div class="modal-title">Environment diagnostics</div>
              <div class="modal-subtitle">Checks from cpc doctor</div>
            </div>
          </div>
          <div class="modal-body">
            <Show when={props.fixError}>
              {(err) => (
                <div class="notice error">
                  <span class="notice-icon">
                    <TriangleAlert class="icon-svg" aria-hidden="true" />
                  </span>
                  <span class="notice-body">
                    <span class="notice-title">Could not run auto-fix</span>
                    <span class="notice-text">{err()}</span>
                  </span>
                </div>
              )}
            </Show>

            <Show when={props.fixReport}>
              {(report) => (
                <>
                  <Show when={report().fixed.length > 0}>
                    <div class="notice ok">
                      <span class="notice-icon">
                        <Check class="icon-svg" aria-hidden="true" />
                      </span>
                      <span class="notice-body">
                        <span class="notice-title">Fixed automatically</span>
                        <For each={report().fixed}>
                          {(line) => <span class="notice-text">{line}</span>}
                        </For>
                      </span>
                    </div>
                  </Show>
                  <Show when={report().manual.length > 0}>
                    <div class="notice warning">
                      <span class="notice-icon">
                        <CircleHelp class="icon-svg" aria-hidden="true" />
                      </span>
                      <span class="notice-body">
                        <span class="notice-title">Manual step needed</span>
                        <For each={report().manual}>
                          {(line) => <span class="notice-text">{line}</span>}
                        </For>
                        <Show when={report().openSettings}>
                          <div class="settings-actions">
                            <button
                              class="btn btn-sm"
                              type="button"
                              onClick={props.onOpenSettings}
                            >
                              Open GitHub settings
                            </button>
                          </div>
                        </Show>
                      </span>
                    </div>
                  </Show>
                  <Show when={report().failed.length > 0}>
                    <div class="notice error">
                      <span class="notice-icon">
                        <TriangleAlert class="icon-svg" aria-hidden="true" />
                      </span>
                      <span class="notice-body">
                        <span class="notice-title">Could not fix</span>
                        <For each={report().failed}>
                          {(line) => <span class="notice-text">{line}</span>}
                        </For>
                      </span>
                    </div>
                  </Show>
                </>
              )}
            </Show>

            <For each={props.checks}>
              {(check) => (
                <div class={`doctor-row ${check.status}`}>
                  <span class="doctor-icon">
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
          <div class="modal-footer">
            <Show when={hasIssues()}>
              <button
                class="btn btn-primary modal-footer-spacer"
                type="button"
                disabled={props.fixing}
                onClick={props.onFixAll}
              >
                <Show when={props.fixing} fallback="Fix all">
                  <span class="spinner" aria-hidden="true">
                    <LoaderCircle class="icon-svg" />
                  </span>
                  Fixing…
                </Show>
              </button>
            </Show>
            <button
              class="btn"
              type="button"
              disabled={props.fixing}
              onClick={props.onRefresh}
            >
              Check again
            </button>
            <button
              class="btn"
              type="button"
              disabled={props.fixing}
              onClick={props.onClose}
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}

export function SourceDialog(props: {
  state: SourceDialogState;
  previewLoading: boolean;
  adding: boolean;
  onManualUrlChange: (url: string) => void;
  onPreviewManual: () => void;
  onSelectPackage: (candidate: PackageCandidate) => void;
  onSelectCandidate: (candidate: SourceCandidate) => void;
  onAssetChange: (asset: string) => void;
  onAdd: () => void;
  onClose: () => void;
}) {
  const selectedPackage = () =>
    props.state.packages.find(
      (candidate) => packageKey(candidate) === props.state.selectedPackage,
    );

  return (
    <Show when={props.state.open}>
      <div
        class="modal-backdrop"
        role="dialog"
        aria-modal="true"
        aria-label={`Choose update source for ${props.state.name}`}
        onClick={(event) => {
          if (event.target === event.currentTarget) props.onClose();
        }}
      >
        <div class="modal-card">
          <div class="modal-head">
            <div>
              <div class="modal-title">Choose update source for {props.state.name}</div>
              <div class="modal-subtitle">
                Pick a package or GitHub repository, or paste a repository URL.
              </div>
            </div>
          </div>

          <div class="modal-body">
            <div class="field-row">
              <input
                class="text-input"
                type="text"
                placeholder="https://github.com/owner/repo or owner/repo"
                value={props.state.manualUrl}
                onInput={(event) => props.onManualUrlChange(event.currentTarget.value)}
              />
              <button
                class="btn"
                type="button"
                disabled={props.previewLoading}
                onClick={props.onPreviewManual}
              >
                Check link
              </button>
            </div>

            <Show when={props.state.packages.length > 0}>
              <div class="meta-heading">Package managers</div>
              <div class="candidate-list">
                <For each={props.state.packages}>
                  {(candidate) => (
                    <button
                      class={`candidate-card${
                        props.state.selectedPackage === packageKey(candidate) ? " selected" : ""
                      }`}
                      type="button"
                      onClick={() => props.onSelectPackage(candidate)}
                    >
                      <span class="candidate-head">
                        <span class="candidate-name">{candidate.name}</span>
                        <span class="chip fam-system">{candidate.source}</span>
                      </span>
                      <span class="candidate-meta mono">
                        {candidate.id}
                        {candidate.version ? ` · ${candidate.version}` : ""}
                      </span>
                    </button>
                  )}
                </For>
              </div>
            </Show>

            <div class="meta-heading">GitHub repositories</div>
            <Show
              when={props.state.candidates.length > 0}
              fallback={
                <p class="settings-line muted">
                  No likely GitHub repositories found. Paste a repository link above.
                </p>
              }
            >
              <div class="candidate-list">
                <For each={props.state.candidates}>
                  {(candidate) => (
                    <button
                      class={`candidate-card${
                        props.state.selected === candidate.fullName ? " selected" : ""
                      }`}
                      type="button"
                      disabled={props.previewLoading}
                      onClick={() => props.onSelectCandidate(candidate)}
                    >
                      <span class="candidate-head">
                        <span class="candidate-name mono">{candidate.fullName}</span>
                        <span class="candidate-stars">
                          <Star class="icon-svg" aria-hidden="true" />
                          {candidate.stars}
                        </span>
                      </span>
                      <Show when={candidate.description}>
                        <span class="candidate-desc">{candidate.description}</span>
                      </Show>
                      <span class="candidate-meta">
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

            <Show when={props.previewLoading}>
              <p class="settings-line muted">Checking repository…</p>
            </Show>

            <Show when={props.state.error}>
              {(err) => (
                <div class="notice error">
                  <span class="notice-text">{err()}</span>
                </div>
              )}
            </Show>

            <Show when={selectedPackage()}>
              {(candidate) => (
                <div class="source-preview">
                  <div class="candidate-name mono">{candidate().id}</div>
                  <div class="candidate-meta">
                    {candidate().source} · {candidate().name}
                    {candidate().version ? ` · ${candidate().version}` : ""}
                  </div>
                </div>
              )}
            </Show>

            <Show when={props.state.preview}>
              {(preview) => (
                <div class="source-preview">
                  <div class="candidate-name mono">{preview().fullName}</div>
                  <Show when={preview().description}>
                    <p class="settings-line muted">{preview().description}</p>
                  </Show>
                  <div class="candidate-meta">
                    {preview().latestTag
                      ? `Latest release: ${preview().latestTag}${preview().latestReleased ? ` (${preview().latestReleased})` : ""}`
                      : "No published release"}
                  </div>
                  <div class="candidate-meta mono">
                    {preview().selectedAsset
                      ? `Installer: ${preview().selectedAsset}`
                      : "No compatible installer asset for this platform"}
                  </div>
                  <Show when={preview().compatibleAssets.length > 0}>
                    <label class="field-label">
                      <span>Installer asset</span>
                      <select
                        class="text-input"
                        value={props.state.asset}
                        onChange={(event) => props.onAssetChange(event.currentTarget.value)}
                      >
                        <option value="">Automatic</option>
                        <For each={preview().compatibleAssets}>
                          {(asset) => <option value={asset}>{asset}</option>}
                        </For>
                      </select>
                    </label>
                  </Show>
                  <Show when={preview().warning}>
                    {(warning) => <p class="plan-note warn">{warning()}</p>}
                  </Show>
                </div>
              )}
            </Show>
          </div>

          <div class="modal-footer">
            <button class="btn btn-ghost" type="button" onClick={props.onClose}>
              Cancel
            </button>
            <button
              class="btn btn-primary"
              type="button"
              disabled={
                props.adding ||
                props.previewLoading ||
                (!props.state.selectedPackage && !props.state.preview?.selectedAsset)
              }
              onClick={props.onAdd}
            >
              {props.adding ? "Adding…" : "Add source"}
            </button>
          </div>
        </div>
      </div>
    </Show>
  );
}

export function UninstallDialog(props: {
  pending: { key: string; plan: UninstallPlan } | null;
  selectedIds: Set<string>;
  busy: boolean;
  onToggleItem: (id: string) => void;
  onToggleAll: (plan: UninstallPlan) => void;
  onConfirm: (plan: UninstallPlan, key: string) => void;
  onClose: () => void;
}) {
  return (
    <Show when={props.pending}>
      {(pending) => {
        const plan = () => pending().plan;
        const allSelected = () =>
          plan().items.every((item) => props.selectedIds.has(item.id));
        return (
          <div
            class="modal-backdrop"
            role="dialog"
            aria-modal="true"
            aria-label="Uninstall preview"
          >
            <div class="modal-card">
              <div class="modal-head">
                <div>
                  <div class="modal-title">Uninstall {plan().name}?</div>
                  <div class="modal-subtitle mono">
                    {plan().method === "manual" ? "Application bundle" : plan().method}
                    {plan().bundlePath ? ` · ${plan().bundlePath}` : ""}
                  </div>
                </div>
              </div>

              <div class="modal-body">
                <Show when={plan().command}>
                  {(cmd) => (
                    <div class="cli-box">
                      <span class="cli-code" title={cmd()}>
                        {cmd()}
                      </span>
                    </div>
                  )}
                </Show>

                <Show
                  when={plan().items.length > 0}
                  fallback={
                    plan().autoCleanup || plan().notes.length === 0 ? (
                      <p class="plan-note">
                        {plan().autoCleanup
                          ? "Leftover files and shortcuts will be cleaned up automatically."
                          : "No leftover files were found."}
                      </p>
                    ) : null
                  }
                >
                  <div class="section-bar">
                    <span class="section-label">
                      {plan().items.length} leftover{plan().items.length === 1 ? "" : "s"} found
                    </span>
                    <button
                      class="btn btn-sm"
                      type="button"
                      disabled={props.busy}
                      onClick={() => props.onToggleAll(plan())}
                    >
                      {allSelected() ? "Clear" : "Select all"}
                    </button>
                  </div>
                  <div class="plan-list">
                    <For each={plan().items}>
                      {(item) => (
                        <label class={`plan-item${item.risky ? " risky" : ""}`}>
                          <input
                            type="checkbox"
                            checked={props.selectedIds.has(item.id)}
                            disabled={props.busy}
                            onChange={() => props.onToggleItem(item.id)}
                          />
                          <span class="plan-item-body">
                            <span class="plan-item-head">
                              <span class="plan-item-label">{item.label}</span>
                              <Show when={item.requiresAdmin}>
                                <span class="chip">admin</span>
                              </Show>
                              <Show when={item.risky}>
                                <span class="chip warn">shared</span>
                              </Show>
                              <span class="plan-item-size">{formatBytes(item.size)}</span>
                            </span>
                            <span class="plan-item-path" title={item.path ?? item.id}>
                              {item.path ?? item.id}
                            </span>
                            <Show when={item.note}>
                              {(note) => <span class="plan-note">{note()}</span>}
                            </Show>
                          </span>
                        </label>
                      )}
                    </For>
                  </div>
                </Show>

                <For each={plan().notes}>
                  {(note) => <p class="plan-note">{note}</p>}
                </For>

                <Show when={plan().adminRequired && props.selectedIds.size > 0}>
                  <p class="plan-note warn">
                    Administrator authorisation will be requested when needed.
                  </p>
                </Show>
              </div>

              <div class="modal-footer">
                <button
                  class="btn btn-ghost"
                  type="button"
                  disabled={props.busy}
                  onClick={props.onClose}
                >
                  Cancel
                </button>
                <button
                  class="btn btn-danger"
                  type="button"
                  disabled={props.busy}
                  onClick={() => props.onConfirm(plan(), pending().key)}
                >
                  Uninstall
                </button>
              </div>
            </div>
          </div>
        );
      }}
    </Show>
  );
}
