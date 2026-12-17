import { For, Show, createMemo, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

type UpdateView = {
  package: string;
  provider: string;
  name: string;
  version: string | null;
  available: string;
  currentReleased: string | null;
  availableReleased: string | null;
};

type CheckView = {
  updates: UpdateView[];
  errors: string[];
};

type InstallProgress = {
  done: number;
  total: number;
  name: string;
  package: string;
};

type InstallResult = {
  package: string;
  name: string;
  ok: boolean;
  error: string | null;
};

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
  keptPaths: string[];
  warnings: string[];
};

type Activity = {
  id: number;
  name: string;
  ok: boolean;
  detail: string;
  tooltip: string;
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

const keyOf = (update: UpdateView) => `${update.provider}:${update.package}`;

function displayVersion(version: string | null): string {
  if (!version) return "—";
  const plus = version.indexOf("+");
  return plus === -1 ? version : version.slice(0, plus);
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

function SearchIcon() {
  return (
    <svg class="icon-svg" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M7 2.5a4.5 4.5 0 1 0 2.8 8.02l3.09 3.09a.75.75 0 0 0 1.06-1.06l-3.09-3.09A4.5 4.5 0 0 0 7 2.5Zm-3 4.5a3 3 0 1 1 6 0 3 3 0 0 1-6 0Z"
        fill="currentColor"
      />
    </svg>
  );
}

function RefreshIcon() {
  return (
    <svg class="icon-svg" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9v-1.8a.75.75 0 0 1 1.5 0v3.2a.75.75 0 0 1-.75.75H9.4a.75.75 0 0 1 0-1.5h1.55A4 4 0 1 0 12 8a.75.75 0 0 1 1.5 0Z"
        fill="currentColor"
      />
    </svg>
  );
}

function CheckIcon() {
  return (
    <svg class="icon-svg" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M13.28 4.22a.75.75 0 0 1 0 1.06l-6.5 6.5a.75.75 0 0 1-1.06 0l-3-3a.75.75 0 1 1 1.06-1.06l2.47 2.47 5.97-5.97a.75.75 0 0 1 1.06 0Z"
        fill="currentColor"
      />
    </svg>
  );
}

function TrashIcon() {
  return (
    <svg class="icon-svg" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M6.5 2.25h3a.75.75 0 0 1 .75.75v.5h2.25a.75.75 0 0 1 0 1.5h-.5l-.52 8.02a1.5 1.5 0 0 1-1.49 1.38H6.01a1.5 1.5 0 0 1-1.49-1.38L4 5h-.5a.75.75 0 0 1 0-1.5h2.25V3c0-.41.34-.75.75-.75Zm-1 2.75.47 7.35c.02.21.2.38.42.38h3.98c.22 0 .4-.17.42-.38L11.5 5h-6Zm2 1.75a.75.75 0 0 1 .75.75v2.5a.75.75 0 0 1-1.5 0V7.5a.75.75 0 0 1 .75-.75Zm2.25.75a.75.75 0 0 1 1.5 0v2.5a.75.75 0 0 1-1.5 0V7.5Z"
        fill="currentColor"
      />
    </svg>
  );
}

function App() {
  const [updates, setUpdates] = createSignal<UpdateView[]>([]);
  const [errors, setErrors] = createSignal<string[]>([]);
  const [selected, setSelected] = createSignal<Set<string>>(new Set());
  const [query, setQuery] = createSignal("");
  const [searchOpen, setSearchOpen] = createSignal(false);
  const [phase, setPhase] = createSignal<Phase>("checking");
  const [progress, setProgress] = createSignal<InstallProgress | null>(null);
  const [activity, setActivity] = createSignal<Activity[]>([]);
  const [checkError, setCheckError] = createSignal<string | null>(null);
  const [installError, setInstallError] = createSignal<string | null>(null);
  const [uninstallError, setUninstallError] = createSignal<string | null>(null);
  const [logPath, setLogPath] = createSignal<string | null>(null);
  const [activityOpen, setActivityOpen] = createSignal(true);
  const [confirmingKey, setConfirmingKey] = createSignal<string | null>(null);
  const [uninstalling, setUninstalling] = createSignal<Uninstalling | null>(null);

  let searchInput: HTMLInputElement | undefined;
  let nextActivityId = 1;

  const busy = createMemo(() => phase() !== "ready" || uninstalling() !== null);

  const filtered = createMemo(() => {
    const needle = query().trim().toLowerCase();
    if (!needle) return updates();
    return updates().filter((update) =>
      [update.name, update.package, update.provider, update.available, update.version ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  });

  const selectedCount = createMemo(
    () => updates().filter((update) => selected().has(keyOf(update))).length,
  );

  const allVisibleSelected = createMemo(() => {
    const visible = filtered();
    return visible.length > 0 && visible.every((update) => selected().has(keyOf(update)));
  });

  const statusText = createMemo(() => {
    if (phase() === "checking") return "Checking for updates…";
    if (phase() === "installing") {
      const current = progress();
      if (!current) return "Preparing installation…";
      return `Installing ${current.done + 1} of ${current.total} · ${current.name}`;
    }
    const removing = uninstalling();
    if (removing) return `Uninstalling ${removing.name}…`;
    if (checkError() || installError() || uninstallError()) return "Something went wrong";
    const count = updates().length;
    if (count === 0) return "Everything is up to date";
    if (errors().length > 0) {
      return `${count} update${count === 1 ? "" : "s"} · ${errors().length} check error${errors().length === 1 ? "" : "s"}`;
    }
    return `${count} update${count === 1 ? "" : "s"} available`;
  });

  async function runCheck(clearActionErrors = false) {
    if (clearActionErrors) {
      setInstallError(null);
      setUninstallError(null);
    }
    setPhase("checking");
    setCheckError(null);
    setProgress(null);
    setConfirmingKey(null);
    try {
      const result = await invoke<CheckView>("check_updates", { profilePath: null });
      setUpdates(result.updates);
      setErrors(result.errors);
      const available = new Set(result.updates.map(keyOf));
      setSelected((previous) => new Set([...previous].filter((key) => available.has(key))));
    } catch (error) {
      setUpdates([]);
      setErrors([]);
      setCheckError(String(error));
    } finally {
      setPhase("ready");
    }
  }

  let installInFlight = false;
  async function installSelected() {
    if (installInFlight) return;
    installInFlight = true;
    try {
      const keys = updates()
        .filter((update) => selected().has(keyOf(update)))
        .map(keyOf);
      setPhase("installing");
      setInstallError(null);
      setUninstallError(null);
      setProgress(null);
      setActivity([]);
      setConfirmingKey(null);
      try {
        const summary = await invoke<InstallSummary>("install_updates", {
          profilePath: null,
          keys,
        });
        if (summary.logPath) setLogPath(summary.logPath);
      } catch (error) {
        setInstallError(String(error));
      }
      setSelected(new Set<string>());
      await runCheck();
    } finally {
      installInFlight = false;
    }
  }

  async function uninstallApp(update: UpdateView) {
    const key = keyOf(update);
    setConfirmingKey(null);
    setUninstalling({ key, name: update.name });
    setUninstallError(null);
    try {
      const summary = await invoke<UninstallSummary>("uninstall_app", { key });
      const count = summary.removedPaths.length + summary.removedRegistryKeys.length;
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
    } catch (error) {
      const message = String(error);
      setUninstallError(message);
      pushActivity({ name: update.name, ok: false, detail: message, tooltip: message });
    } finally {
      setUninstalling(null);
    }
    await runCheck();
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

  function toggleAllVisible() {
    const visible = filtered();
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
    listen<InstallProgress>("install-progress", (event) => {
      setProgress(event.payload);
    }),
  );
  track(
    listen<InstallResult>("install-result", (event) => {
      const result = event.payload;
      pushActivity({
        name: result.name,
        ok: result.ok,
        detail: result.ok ? "Updated" : (result.error ?? "Update failed"),
        tooltip: result.ok ? "Updated" : (result.error ?? "Update failed"),
      });
    }),
  );
  onCleanup(() => {
    disposed = true;
    for (const unlisten of unlisteners) unlisten();
  });

  queueMicrotask(() => void runCheck());

  const closeWindow = () => void getCurrentWindow().close();

  return (
    <div class="window">
      <div class="search-row" data-tauri-drag-region>
        <Show
          when={searchOpen()}
          fallback={<span class="app-title">chipacabra</span>}
        >
          <div class="search-field">
            <span class="search-icon">
              <SearchIcon />
            </span>
            <input
              ref={searchInput}
              class="search-input"
              type="text"
              placeholder="Search apps…"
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
                ×
              </button>
            </Show>
          </div>
        </Show>
        <button
          class="search-toggle"
          type="button"
          aria-label={searchOpen() ? "Close search" : "Search"}
          title={searchOpen() ? "Close search" : "Search"}
          onClick={toggleSearch}
        >
          <SearchIcon />
        </button>
        <button class="window-close" type="button" aria-label="Close window" onClick={closeWindow}>
          ×
        </button>
      </div>

      <main class="content">
        <Show when={phase() === "checking"}>
          <div class="checking">
            <div class="section-head">
              <span class="section-title">Updates</span>
            </div>
            <div class="update-list">
              <For each={Array.from({ length: 5 })}>
                {() => (
                  <div class="update-row skeleton">
                    <span class="tile-icon shimmer" />
                    <span class="skeleton-lines">
                      <span class="skeleton-line wide" />
                      <span class="skeleton-line" />
                    </span>
                  </div>
                )}
              </For>
            </div>
            <p class="checking-note">Checking winget, brew and GitHub…</p>
          </div>
        </Show>

        <Show when={phase() !== "checking"}>
          <Show when={filtered().length > 0}>
            <div class="section-head">
              <span class="section-title">Updates</span>
              <span class="section-count">{filtered().length}</span>
              <button class="pill" type="button" disabled={busy()} onClick={toggleAllVisible}>
                {allVisibleSelected() ? "Clear" : "Select all"}
              </button>
            </div>
            <div class="update-list">
              <For each={filtered()}>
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
                        title={`${update.name} · ${update.provider}\n${update.version ?? "unknown"} → ${update.available}`}
                        onClick={() => toggle(update)}
                      >
                        <span
                          class="tile-icon"
                          style={{ "--tile-color": tileColor(update.name) }}
                        >
                          {initials(update.name)}
                          <Show when={isSelected()}>
                            <span class="tile-check">
                              <CheckIcon />
                            </span>
                          </Show>
                        </span>
                        <span class="row-text">
                          <span class="row-name">{update.name}</span>
                          <span class="row-provider">{update.provider}</span>
                        </span>
                        <span class="row-versions">
                          <span class="version-group version-current-group">
                            <span class="version-current">
                              {displayVersion(update.version)}
                            </span>
                            <Show when={update.currentReleased}>
                              {(date) => <span class="version-date">{date()}</span>}
                            </Show>
                          </span>
                          <span class="version-arrow">→</span>
                          <span class="version-group version-new-group">
                            <span class="version-new">
                              {displayVersion(update.available)}
                            </span>
                            <Show when={update.availableReleased}>
                              {(date) => <span class="version-date">{date()}</span>}
                            </Show>
                          </span>
                        </span>
                      </button>
                      <Show
                        when={confirmingKey() === key}
                        fallback={
                          <button
                            class="row-action"
                            type="button"
                            aria-label={`Uninstall ${update.name}`}
                            title={`Uninstall ${update.name}`}
                            disabled={busy()}
                            onClick={() => setConfirmingKey(key)}
                          >
                            <TrashIcon />
                          </button>
                        }
                      >
                        <span class="row-confirm">
                          <button
                            class="confirm-remove"
                            type="button"
                            disabled={busy()}
                            onClick={() => void uninstallApp(update)}
                          >
                            Remove
                          </button>
                          <button
                            class="confirm-cancel"
                            type="button"
                            aria-label="Cancel uninstall"
                            disabled={busy()}
                            onClick={() => setConfirmingKey(null)}
                          >
                            ×
                          </button>
                        </span>
                      </Show>
                    </div>
                  );
                }}
              </For>
            </div>
          </Show>

          <Show when={phase() === "ready" && updates().length === 0 && !checkError()}>
            <div class="empty">
              <span class="empty-icon">
                <CheckIcon />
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
            <div class="section-head activity-head">
              <span class="section-title">Activity</span>
              <button
                class="pill"
                type="button"
                onClick={() => setActivityOpen((open) => !open)}
              >
                {activityOpen() ? "Hide" : "Show"}
              </button>
            </div>
            <Show when={activityOpen()}>
              <div class="activity-grid">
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
            </Show>
          </Show>

          <Show when={checkError()}>
            {(message) => (
              <div class="notice error">
                <span class="notice-icon">!</span>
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
                <span class="notice-icon">!</span>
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
                <span class="notice-icon">!</span>
                <span class="notice-body">
                  <span class="notice-title">Could not uninstall application</span>
                  <span class="notice-text">{message()}</span>
                </span>
              </div>
            )}
          </Show>

          <Show when={errors().length > 0}>
            <details class="notice warning">
              <summary>
                <span class="notice-icon">!</span>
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
          <span class="status-text" title={statusText()}>
            {statusText()}
          </span>
        </span>
        <button
          class="ghost-button"
          type="button"
          aria-label="Refresh updates"
          title="Refresh updates"
          disabled={busy()}
          onClick={() => void runCheck(true)}
        >
          <RefreshIcon />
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
    </div>
  );
}

export default App;
