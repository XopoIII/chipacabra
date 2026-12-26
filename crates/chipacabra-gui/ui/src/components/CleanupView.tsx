import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import Check from "lucide-solid/icons/check";
import ChevronRight from "lucide-solid/icons/chevron-right";
import FolderOpen from "lucide-solid/icons/folder-open";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import Trash from "lucide-solid/icons/trash";
import X from "lucide-solid/icons/x";
import { t, type TranslationKey } from "../i18n";
import type {
  InspectorTarget,
  LeftoverKind,
  LeftoverView,
  MaintenanceAction,
  MaintenanceOutcome,
} from "../types";
import {
  compactPath,
  formatBytes,
  leftoverGroupTitle,
  leftoverRiskLabel,
  providerChipClass,
  resolveText,
} from "../utils";

type LeftoverGroup = {
  kind: LeftoverKind;
  title: string;
  items: LeftoverView[];
  totalBytes: number;
};

export function CleanupView(props: {
  leftovers: LeftoverView[];
  totalBytes: number;
  providers: { provider: string; count: number }[];
  inspectorTarget: InspectorTarget | null;
  confirmId: string | null;
  busy: boolean;
  isLeftoverBlocked?: (item: LeftoverView) => boolean;
  isActionBlocked?: (action: MaintenanceAction, path?: string | null) => boolean;
  onFocus: (item: LeftoverView) => void;
  onRequestDelete: (id: string | null) => void;
  onConfirmDelete: (item: LeftoverView) => void;
  onConfirmDeleteAll: (items: LeftoverView[]) => void;
  onCleaned?: () => void;
  onActionFinished?: () => void;
}) {
  const [collapsedKinds, setCollapsedKinds] = createSignal<Set<string>>(new Set());
  const [actions, setActions] = createSignal<MaintenanceAction[]>([]);
  const [loadingActions, setLoadingActions] = createSignal(false);
  const [expandedActions, setExpandedActions] = createSignal<Set<string>>(new Set());
  const [confirmAction, setConfirmAction] = createSignal<string | null>(null);
  const [confirmPath, setConfirmPath] = createSignal<{
    actionId: string;
    path: string;
  } | null>(null);
  const [running, setRunning] = createSignal<{
    actionId: string;
    path: string | null;
  } | null>(null);
  const [confirmAllLeftovers, setConfirmAllLeftovers] = createSignal(false);
  const [confirmAllGroup, setConfirmAllGroup] = createSignal<string | null>(null);
  const [results, setResults] = createSignal<
    Record<string, { ok: boolean; text: string; detail?: string | null }>
  >({});
  const [pathResults, setPathResults] = createSignal<
    Record<string, { ok: boolean; text: string; detail?: string | null }>
  >({});
  const leftoverBlocked = (item: LeftoverView) => Boolean(props.isLeftoverBlocked?.(item));
  const anyLeftoverBlocked = () => props.leftovers.some(leftoverBlocked);

  const providerNames = (providers: { provider: string }[]) =>
    [...providers.map((item) => item.provider), "storage", "chipacabra"].filter(
      (provider, index, list) => list.indexOf(provider) === index,
    );
  let lastProviders: string | null = null;
  let loadToken = 0;

  async function loadActions(providers: string[], showLoading = false) {
    if (showLoading) setLoadingActions(true);
    const token = ++loadToken;
    try {
      const loaded = await invoke<MaintenanceAction[] | null>("maintenance_plan", {
        providers,
      });
      if (token === loadToken) setActions(Array.isArray(loaded) ? loaded : []);
    } catch {
      if (token === loadToken) setActions([]);
    } finally {
      if (token === loadToken && showLoading) setLoadingActions(false);
    }
  }

  createEffect(
    () => props.providers,
    (providers) => {
      const key = providers.map((item) => item.provider).join("|");
      if (key === lastProviders) return;
      lastProviders = key;
      void loadActions(providerNames(providers), true);
    },
  );

  async function refreshProvider(provider: string) {
    const token = ++loadToken;
    try {
      const loaded = await invoke<MaintenanceAction[] | null>("maintenance_plan", {
        providers: [provider],
      });
      if (token !== loadToken) return;
      const next = Array.isArray(loaded) ? loaded : [];
      setActions((previous) => [
        ...previous.filter((item) => item.provider !== provider),
        ...next,
      ]);
    } catch {
      // Keep the previous plan when a background refresh fails.
    }
  }

  function resultText(outcome: MaintenanceOutcome | null) {
    const freed = outcome?.freedBytes;
    const removed = outcome?.removedItems ?? 0;
    const base = outcome?.cancelled
      ? t("cleanup.stopped")
      : freed != null && freed > 0
        ? removed > 0
          ? t("cleanup.cleaned", {
              size: formatBytes(freed),
              count: removed,
            })
          : t("cleanup.cleanedSize", { size: formatBytes(freed) })
        : removed > 0
          ? t("cleanup.cleanedNoSize", { count: removed })
          : t("cleanup.done");
    const warning = outcome?.warnings?.[0];
    return {
      text: warning ? `${base} · ${warning.slice(0, 220)}` : base,
      detail: outcome?.output ?? warning ?? null,
    };
  }

  async function runAction(action: MaintenanceAction, path: string | null = null) {
    if (running() !== null) return;
    const pathKey = path === null ? null : `${action.id}\u0000${path}`;
    setRunning({ actionId: action.id, path });
    setConfirmAction(null);
    setConfirmPath(null);
    try {
      const args: Record<string, unknown> = {
        provider: action.provider,
        actionId: action.id,
      };
      if (path !== null) args.path = path;
      const outcome = await invoke<MaintenanceOutcome>("run_maintenance", args);
      const { text, detail } = resultText(outcome ?? null);
      const entry = { ok: !outcome?.cancelled, text, detail };
      setResults((previous) => ({ ...previous, [action.id]: entry }));
      if (pathKey !== null) {
        setPathResults((previous) => ({ ...previous, [pathKey]: entry }));
      }
      props.onCleaned?.();
    } catch (error) {
      const entry = {
        ok: false,
        text: t("cleanup.cleanFailed", { error: String(error) }),
      };
      setResults((previous) => ({ ...previous, [action.id]: entry }));
      if (pathKey !== null) {
        setPathResults((previous) => ({ ...previous, [pathKey]: entry }));
      }
    } finally {
      setRunning(null);
      props.onActionFinished?.();
    }
    void refreshProvider(action.provider);
  }

  const actionPaths = (action: MaintenanceAction) =>
    action.pathDetails && action.pathDetails.length > 0
      ? action.pathDetails
      : action.paths.map((path) => ({ path, sizeBytes: 0 }));

  function toggleExpanded(actionId: string) {
    setExpandedActions((previous) => {
      const next = new Set(previous);
      if (next.has(actionId)) next.delete(actionId);
      else next.add(actionId);
      return next;
    });
  }

  const maintenanceGroups = createMemo(() => {
    const order = providerNames(props.providers);
    const map = new Map<string, MaintenanceAction[]>();
    for (const action of actions()) {
      const list = map.get(action.provider) ?? [];
      list.push(action);
      map.set(action.provider, list);
    }
    return order
      .map((provider) => ({ provider, actions: map.get(provider) ?? [] }))
      .filter((group) => group.actions.length > 0);
  });

  const actionPreview = (action: MaintenanceAction) => {
    if (action.command) return action.command;
    const paths = actionPaths(action);
    if (paths.length === 0) return "";
    const shown = paths.slice(0, 2).map((detail) => compactPath(detail.path)).join(" · ");
    return paths.length > 2 ? `${shown} · +${paths.length - 2}` : shown;
  };

  const providerLabel = (provider: string) => (provider === "wsl" ? "WSL2" : provider);

  const actionTitle = (action: MaintenanceAction) =>
    action.target
      ? `${t(action.titleKey as TranslationKey)} · ${action.target}`
      : t(action.titleKey as TranslationKey);

  function toggleKind(kind: string) {
    setCollapsedKinds((previous) => {
      const next = new Set(previous);
      if (next.has(kind)) next.delete(kind);
      else next.add(kind);
      return next;
    });
  }

  const groups = createMemo<LeftoverGroup[]>(() => {
    const map = new Map<LeftoverKind, LeftoverView[]>();
    for (const item of props.leftovers) {
      const list = map.get(item.kind) ?? [];
      list.push(item);
      map.set(item.kind, list);
    }
    return [...map.entries()].map(([kind, items]) => ({
      kind,
      title: leftoverGroupTitle(kind),
      items,
      totalBytes: items.reduce((sum, entry) => sum + (entry.sizeBytes ?? 0), 0),
    }));
  });

  return (
    <>
      <Show
        when={props.leftovers.length > 0}
        fallback={
          <div class="empty-state">
            <span class="empty-badge">
              <Check class="icon-svg" aria-hidden="true" />
            </span>
            <span class="empty-title">{t("cleanup.emptyTitle")}</span>
            <span class="empty-desc">{t("cleanup.emptyDesc")}</span>
          </div>
        }
      >
        <div class="section-bar">
          <span class="section-label">
            {t("cleanup.leftovers", { count: props.leftovers.length })}
          </span>
          <div class="section-actions">
            <Show when={props.totalBytes > 0}>
              <span class="chip accent">
                {t("cleanup.free", { size: formatBytes(props.totalBytes) })}
              </span>
            </Show>
            <div
              class={`confirm-anchor${confirmAllLeftovers() ? " bulk-confirm" : ""}`}
            >
              <Show when={confirmAllLeftovers()}>
                <button
                  class="icon-btn confirm-cancel"
                  type="button"
                  aria-label={t("cleanup.cancelDeleteAria")}
                  disabled={props.busy}
                  onClick={() => setConfirmAllLeftovers(false)}
                >
                  <X class="icon-svg" aria-hidden="true" />
                </button>
              </Show>
              <button
                class={`btn btn-sm confirm-button${confirmAllLeftovers() ? " btn-danger" : ""}`}
                type="button"
                disabled={props.busy || anyLeftoverBlocked()}
                onClick={() => {
                  if (confirmAllLeftovers()) {
                    props.onConfirmDeleteAll(props.leftovers);
                    setConfirmAllLeftovers(false);
                  } else {
                    setConfirmAllLeftovers(true);
                  }
                }}
              >
                <span class="confirm-label-stack">
                  <span class="confirm-label-measure" aria-hidden="true">
                    {t("cleanup.confirmDeleteAll")}
                  </span>
                  <span class="confirm-label">
                    {confirmAllLeftovers()
                      ? t("cleanup.confirmDeleteAll")
                      : t("cleanup.deleteAll")}
                  </span>
                </span>
              </button>
            </div>
          </div>
        </div>

        <For each={groups()}>
          {(group) => {
            const open = () => !collapsedKinds().has(group.kind);
            return (
              <div class="group-card">
                <div class="group-head">
                  <button
                    class="group-toggle"
                    type="button"
                    aria-expanded={open() ? "true" : "false"}
                    onClick={() => toggleKind(group.kind)}
                  >
                    <span class={`group-caret${open() ? " open" : ""}`}>
                      <ChevronRight class="icon-svg" aria-hidden="true" />
                    </span>
                    <span class="group-title">{group.title}</span>
                    <Show when={group.totalBytes > 0}>
                      <span class="group-meta">{formatBytes(group.totalBytes)}</span>
                    </Show>
                    <span class="group-count">{group.items.length}</span>
                  </button>
                  <div
                    class={`confirm-anchor${
                      confirmAllGroup() === group.kind ? " bulk-confirm" : ""
                    }`}
                  >
                    <Show when={confirmAllGroup() === group.kind}>
                      <button
                        class="icon-btn confirm-cancel"
                        type="button"
                        aria-label={t("cleanup.cancelDeleteAria")}
                        disabled={props.busy}
                        onClick={() => setConfirmAllGroup(null)}
                      >
                        <X class="icon-svg" aria-hidden="true" />
                      </button>
                    </Show>
                    <button
                      class={`btn btn-sm confirm-button${
                        confirmAllGroup() === group.kind ? " btn-danger" : ""
                      }`}
                      type="button"
                      disabled={props.busy || group.items.some(leftoverBlocked)}
                      aria-label={
                        confirmAllGroup() === group.kind
                          ? undefined
                          : t("cleanup.deleteAllGroupAria", {
                              name: group.title,
                            })
                      }
                      onClick={() => {
                        if (confirmAllGroup() === group.kind) {
                          props.onConfirmDeleteAll(group.items);
                          setConfirmAllGroup(null);
                        } else {
                          setConfirmAllGroup(group.kind);
                        }
                      }}
                    >
                      <span class="confirm-label-stack">
                        <span class="confirm-label-measure" aria-hidden="true">
                          {t("cleanup.confirmDeleteAll")}
                        </span>
                        <span class="confirm-label">
                          {confirmAllGroup() === group.kind
                            ? t("cleanup.confirmDeleteAll")
                            : t("cleanup.deleteAll")}
                        </span>
                      </span>
                    </button>
                  </div>
                </div>

                <Show when={open()}>
                  <div class="group-body">
                    <For each={group.items}>
                      {(item) => {
                        const focused = () =>
                          props.inspectorTarget?.kind === "leftover" &&
                          props.inspectorTarget.id === item.id;
                        const isRisky = Boolean(item.risk && item.risk !== "safe");
                        const detailText = () => resolveText(item.detailMessage, item.detail);
                        const subtitle = () =>
                          item.path ? compactPath(item.path) : detailText();
                        return (
                          <div class={`item-row${focused() ? " focused" : ""}`}>
                            <button
                              class="row-body"
                              type="button"
                              aria-pressed={focused() ? "true" : "false"}
                              onClick={() => props.onFocus(item)}
                            >
                              <span class={`leftover-kind-icon${isRisky ? " warn" : ""}`}>
                                <Show
                                  when={isRisky}
                                  fallback={<FolderOpen class="icon-svg" aria-hidden="true" />}
                                >
                                  <TriangleAlert class="icon-svg" aria-hidden="true" />
                                </Show>
                              </span>
                              <span class="row-info">
                                <span class="row-title-line">
                                  <span class="row-name" title={item.name}>
                                    {item.name}
                                  </span>
                                </span>
                                <span class="row-sub-line">
                                  <Show when={isRisky}>
                                    <span class="chip warn">
                                      {leftoverRiskLabel(item.risk ?? "")}
                                    </span>
                                  </Show>
                                  <span class="row-sub-text mono" title={subtitle()}>
                                    {subtitle()}
                                  </span>
                                </span>
                              </span>
                              <Show when={item.sizeBytes}>
                                {(size) => (
                                  <span class="row-size-tag">{formatBytes(size())}</span>
                                )}
                              </Show>
                            </button>

                            <Show
                              when={props.confirmId === item.id}
                              fallback={
                                <button
                                  class="icon-btn"
                                  type="button"
                                  aria-label={t("cleanup.deleteAria", { name: item.name })}
                                  title={
                                    leftoverBlocked(item)
                                      ? t("operation.blocked")
                                      : t("cleanup.deleteTitle", { name: item.name })
                                  }
                                  disabled={props.busy || leftoverBlocked(item)}
                                  onClick={() => props.onRequestDelete(item.id)}
                                >
                                  <Trash class="icon-svg" aria-hidden="true" />
                                </button>
                              }
                            >
                              <div class="row-hover-actions confirm-anchor">
                                <button
                                  class="icon-btn confirm-cancel"
                                  type="button"
                                  aria-label={t("cleanup.cancelDeleteAria")}
                                  disabled={props.busy}
                                  onClick={() => props.onRequestDelete(null)}
                                >
                                  <X class="icon-svg" aria-hidden="true" />
                                </button>
                                <button
                                  class="btn btn-danger btn-sm confirm-button"
                                  type="button"
                                  disabled={props.busy || leftoverBlocked(item)}
                                  onClick={() => props.onConfirmDelete(item)}
                                >
                                  {t("common.delete")}
                                </button>
                              </div>
                            </Show>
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
      </Show>

      <Show when={props.providers.length > 0 || loadingActions() || actions().length > 0}>
        <div class="section-bar">
          <span class="section-label">{t("cleanup.sources")}</span>
          <span class="section-meta">{t("cleanup.sourcesDesc")}</span>
        </div>
        <div class="maintenance-sources">
          <For each={props.providers}>
            {(item) => (
              <span class={providerChipClass(item.provider)}>
                {providerLabel(item.provider)} · {item.count}
              </span>
            )}
          </For>
        </div>
        <Show when={loadingActions()}>
          <div class="maintenance-list">
            <For each={[0, 1]}>
              {() => (
                <div class="group-card maintenance-card maintenance-loading">
                  <span class="spinner" aria-hidden="true">
                    <LoaderCircle class="icon-svg" />
                  </span>
                  <span>{t("cleanup.loadingSources")}</span>
                </div>
              )}
            </For>
          </div>
        </Show>
        <Show when={!loadingActions()}>
          <div class="maintenance-list">
            <For each={maintenanceGroups()}>
            {(group) => (
              <div class="group-card maintenance-card">
                <div class="maintenance-head">
                  <span class={providerChipClass(group.provider)}>
                    {providerLabel(group.provider)}
                  </span>
                  <span class="group-meta">{group.actions.length}</span>
                </div>
                <div class="group-body">
                  <For each={group.actions}>
                    {(action) => {
                      const result = () => results()[action.id];
                      const runningAction = () => {
                        const active = running();
                        return active?.actionId === action.id && active.path === null;
                      };
                      const confirming = () => confirmAction() === action.id;
                      const expanded = () => expandedActions().has(action.id);
                      const paths = () => actionPaths(action);
                      return (
                        <div class="maintenance-row">
                          <div class="maintenance-info">
                            <span class="maintenance-title">
                              {actionTitle(action)}
                            </span>
                            <span class="maintenance-desc">
                              {t(action.descriptionKey as TranslationKey)}
                            </span>
                            <Show when={actionPreview(action)}>
                              {(preview) => (
                                <span
                                  class="maintenance-preview mono"
                                  title={paths().map((detail) => detail.path).join("\n")}
                                >
                                  {preview()}
                                </span>
                              )}
                            </Show>
                            <Show when={paths().length > 0}>
                              <button
                                class="maintenance-paths-toggle"
                                type="button"
                                aria-expanded={expanded() ? "true" : "false"}
                                onClick={() => toggleExpanded(action.id)}
                              >
                                <span class={`group-caret${expanded() ? " open" : ""}`}>
                                  <ChevronRight class="icon-svg" aria-hidden="true" />
                                </span>
                                {expanded()
                                  ? t("cleanup.hidePaths")
                                  : t("cleanup.showPaths", { count: paths().length })}
                              </button>
                            </Show>
                          </div>
                          <div class="maintenance-side">
                            <Show when={action.sizeBytes != null && action.sizeBytes > 0}>
                              <span class="row-size-tag">
                                {formatBytes(action.sizeBytes ?? 0)}
                              </span>
                            </Show>
                            <Show when={action.requiresAdmin}>
                              <span class="chip warn">{t("common.admin")}</span>
                            </Show>
                            <div
                              class={`confirm-anchor${
                                confirming() ? " maintenance-confirm" : ""
                              }`}
                            >
                              <Show when={confirming()}>
                                <button
                                  class="icon-btn confirm-cancel"
                                  type="button"
                                  aria-label={t("common.cancel")}
                                  disabled={runningAction()}
                                  onClick={() => setConfirmAction(null)}
                                >
                                  <X class="icon-svg" aria-hidden="true" />
                                </button>
                              </Show>
                              <button
                                class={`btn btn-sm confirm-button${
                                  confirming() ? " btn-danger" : " maintenance-clean"
                                }`}
                                type="button"
                                disabled={
                                  confirming()
                                    ? runningAction()
                                    : props.busy ||
                                      running() !== null ||
                                      Boolean(props.isActionBlocked?.(action, null))
                                }
                                onClick={() => {
                                  if (confirming()) void runAction(action);
                                  else {
                                    setConfirmPath(null);
                                    setConfirmAction(action.id);
                                  }
                                }}
                              >
                                <span class="confirm-label-stack">
                                  <span class="confirm-label-measure" aria-hidden="true">
                                    {t("cleanup.confirmClean")}
                                  </span>
                                  <span class="confirm-label-measure" aria-hidden="true">
                                    {t("cleanup.cleaning")}
                                  </span>
                                  <span class="confirm-label">
                                    {runningAction()
                                      ? t("cleanup.cleaning")
                                      : confirming()
                                        ? t("cleanup.confirmClean")
                                        : t("cleanup.clean")}
                                  </span>
                                </span>
                              </button>
                            </div>
                          </div>
                          <Show when={expanded()}>
                            <div class="maintenance-paths">
                              <span class="maintenance-path-hint">
                                {action.command
                                  ? t("cleanup.commandHint")
                                  : t("cleanup.pathHint")}
                              </span>
                              <For each={paths()}>
                                {(detail) => {
                                  const resultKey = `${action.id}\u0000${detail.path}`;
                                  const pathResult = () => pathResults()[resultKey];
                                  const pathRunning = () => {
                                    const active = running();
                                    return (
                                      active?.actionId === action.id &&
                                      active.path === detail.path
                                    );
                                  };
                                  const pathConfirming = () => {
                                    const pending = confirmPath();
                                    return (
                                      pending?.actionId === action.id &&
                                      pending.path === detail.path
                                    );
                                  };
                                  return (
                                    <div class="maintenance-path-row">
                                      <div class="maintenance-path-main">
                                        <span
                                          class="maintenance-path-value mono"
                                          title={detail.path}
                                        >
                                          {detail.path}
                                        </span>
                                        <Show when={detail.sizeBytes > 0}>
                                          <span class="row-size-tag">
                                            {formatBytes(detail.sizeBytes)}
                                          </span>
                                        </Show>
                                      </div>
                                      <Show when={action.command === null}>
                                        <div
                                          class={`confirm-anchor${
                                            pathConfirming() ? " maintenance-confirm" : ""
                                          }`}
                                        >
                                          <Show when={pathConfirming()}>
                                            <button
                                              class="icon-btn confirm-cancel"
                                              type="button"
                                              aria-label={t("common.cancel")}
                                              disabled={pathRunning()}
                                              onClick={() => setConfirmPath(null)}
                                            >
                                              <X class="icon-svg" aria-hidden="true" />
                                            </button>
                                          </Show>
                                          <button
                                            class={`btn btn-sm confirm-button${
                                              pathConfirming()
                                                ? " btn-danger"
                                                : " maintenance-clean"
                                            }`}
                                            type="button"
                                            aria-label={
                                              pathConfirming()
                                                ? undefined
                                                : t("cleanup.cleanPathAria", {
                                                    path: detail.path,
                                                  })
                                            }
                                            disabled={
                                              pathConfirming()
                                                ? pathRunning()
                                                : props.busy ||
                                                  running() !== null ||
                                                  Boolean(
                                                    props.isActionBlocked?.(action, detail.path),
                                                  )
                                            }
                                            onClick={() => {
                                              if (pathConfirming()) {
                                                void runAction(action, detail.path);
                                              } else {
                                                setConfirmAction(null);
                                                setConfirmPath({
                                                  actionId: action.id,
                                                  path: detail.path,
                                                });
                                              }
                                            }}
                                          >
                                            <span class="confirm-label-stack">
                                              <span
                                                class="confirm-label-measure"
                                                aria-hidden="true"
                                              >
                                                {t("cleanup.confirmClean")}
                                              </span>
                                              <span
                                                class="confirm-label-measure"
                                                aria-hidden="true"
                                              >
                                                {t("cleanup.cleaning")}
                                              </span>
                                              <span class="confirm-label">
                                                {pathRunning()
                                                  ? t("cleanup.cleaning")
                                                  : pathConfirming()
                                                    ? t("cleanup.confirmClean")
                                                    : t("cleanup.clean")}
                                              </span>
                                            </span>
                                          </button>
                                        </div>
                                      </Show>
                                      <Show when={pathResult()}>
                                        {(entry) => (
                                          <span
                                            class={`maintenance-path-result${
                                              entry().ok ? "" : " error"
                                            }`}
                                            title={entry().detail ?? undefined}
                                          >
                                            {entry().text}
                                          </span>
                                        )}
                                      </Show>
                                    </div>
                                  );
                                }}
                              </For>
                            </div>
                          </Show>
                          <Show when={result()}>
                            {(entry) => (
                              <span
                                class={`maintenance-result${entry().ok ? "" : " error"}`}
                                title={entry().detail ?? undefined}
                              >
                                {entry().text}
                              </span>
                            )}
                          </Show>
                        </div>
                      );
                    }}
                  </For>
                </div>
              </div>
            )}
          </For>
          </div>
        </Show>
      </Show>

    </>
  );
}
