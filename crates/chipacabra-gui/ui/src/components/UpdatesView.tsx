import { For, Show } from "solid-js";
import ArrowRight from "lucide-solid/icons/arrow-right";
import Check from "lucide-solid/icons/check";
import ChevronRight from "lucide-solid/icons/chevron-right";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import { t } from "../i18n";
import type {
  CheckProgress,
  GroupMode,
  InspectorTarget,
  Phase,
  ProviderGroup,
  Uninstalling,
  UpdateView,
  WslGroup,
} from "../types";
import {
  displayVersion,
  isPendingReboot,
  isSystemUpdate,
  keyOf,
  progressLabel,
  providerChipClass,
  providerLabel,
  requiresRestart,
  versionBump,
  wslManagers,
} from "../utils";
import { AppTile } from "./AppTile";

function UpdateRow(props: {
  update: UpdateView;
  checked: boolean;
  focused: boolean;
  removing: boolean;
  skipping: boolean;
  busy: boolean;
  disableCheck?: boolean;
  systemMode?: boolean;
  onToggleCheck: () => void;
  onFocus: () => void;
  onQuickUpdate: () => void;
  onSkip: () => void;
}) {
  const bump = () => versionBump(props.update.version, props.update.available);
  const showPkgId = () =>
    props.update.package.toLowerCase() !== props.update.name.toLowerCase();
  const allowSkip = () => !props.systemMode && !isSystemUpdate(props.update);
  const pendingReboot = () => isPendingReboot(props.update);
  const restartRequired = () => requiresRestart(props.update);

  return (
    <div
      class={`item-row${props.focused ? " focused" : ""}${props.checked ? " checked" : ""}${
        props.removing ? " removing" : ""
      }`}
    >
      <button
        class={`row-check${props.checked ? " checked" : ""}`}
        type="button"
        role="checkbox"
        aria-checked={props.checked ? "true" : "false"}
        aria-label={t("update.selectAria", { name: props.update.name })}
        disabled={props.disableCheck || pendingReboot()}
        onClick={props.onToggleCheck}
      >
        <Check class="icon-svg" aria-hidden="true" />
      </button>

      <button
        class="row-body"
        type="button"
        aria-pressed={props.focused ? "true" : "false"}
        onClick={props.onFocus}
      >
        <AppTile name={props.update.name} icon={props.update.icon} size="md" />
        <span class="row-info">
          <span class="row-title-line">
            <span class="row-name" title={props.update.name}>
              {props.update.name}
            </span>
            <Show when={showPkgId()}>
              <span class="row-pkg-id" title={props.update.package}>
                {props.update.package}
              </span>
            </Show>
          </span>
          <span class="row-sub-line">
            <span class={providerChipClass(props.update.provider)}>
              {providerLabel(props.update)}
            </span>
            <Show when={bump() === "major"}>
              <span class="chip warn">{t("update.major")}</span>
            </Show>
            <Show when={pendingReboot()}>
              <span class="chip warn">{t("update.restartPending")}</span>
            </Show>
            <Show when={restartRequired()}>
              <span class="chip">{t("update.restartRequired")}</span>
            </Show>
            <span class="ver-pair">
              <span class="ver-old">{displayVersion(props.update.version)}</span>
              <span class="ver-arrow">
                <ArrowRight class="icon-svg" aria-hidden="true" />
              </span>
              <span class={`ver-new${bump() === "major" ? " major" : ""}`}>
                {displayVersion(props.update.available)}
              </span>
            </span>
            <Show when={props.update.availableReleased}>
              {(date) => <span class="ver-date">{date()}</span>}
            </Show>
          </span>
        </span>
      </button>

      <div class="row-hover-actions">
        <Show when={!props.update.wslDistro && !pendingReboot()}>
          <button
            class="btn btn-sm"
            type="button"
            aria-label={t("update.updateAria", { name: props.update.name })}
            disabled={props.busy}
            onClick={props.onQuickUpdate}
          >
            {t("update.update")}
          </button>
          <Show when={allowSkip()}>
            <button
              class="btn btn-ghost btn-sm"
              type="button"
              aria-label={t("update.skipAria", {
                name: props.update.name,
                version: displayVersion(props.update.available),
              })}
              disabled={props.busy}
              onClick={props.onSkip}
            >
              <Show when={props.skipping} fallback={t("update.skip")}>
                <span class="spinner" aria-hidden="true">
                  <LoaderCircle class="icon-svg" />
                </span>
              </Show>
            </button>
          </Show>
        </Show>
      </div>
    </div>
  );
}

export function UpdatesView(props: {
  phase: Phase;
  checkProgress: CheckProgress;
  checkStages: CheckProgress[];
  wslChecking: boolean;
  updates: UpdateView[];
  systemMode?: boolean;
  hostFiltered: UpdateView[];
  providerGroups: ProviderGroup[];
  groupMode: GroupMode;
  collapsedProviders: Set<string>;
  onToggleProviderGroup: (provider: string) => void;
  wslGroups: WslGroup[];
  expandedDistros: Set<string>;
  onToggleDistro: (distro: string) => void;
  onInstallWslGroup: (group: WslGroup) => void;
  onUninstallWslGroup: (group: WslGroup) => void;
  skipped: UpdateView[];
  skippedOpen: boolean;
  onToggleSkipped: () => void;
  selected: Set<string>;
  inspectorTarget: InspectorTarget | null;
  uninstalling: Uninstalling | null;
  skippingKey: string | null;
  restoringKey: string | null;
  busy: boolean;
  allVisibleSelected: boolean;
  query: string;
  checkError: string | null;
  onToggleCheck: (update: UpdateView) => void;
  onToggleAllVisible: () => void;
  onFocusUpdate: (update: UpdateView) => void;
  onFocusSkipped: (update: UpdateView) => void;
  onQuickUpdate: (update: UpdateView) => void;
  onSkip: (update: UpdateView) => void;
  onRestoreSkipped: (update: UpdateView) => void;
}) {
  function renderRow(update: UpdateView, disableCheck = false) {
    const key = keyOf(update);
    return (
      <UpdateRow
        update={update}
        checked={props.selected.has(key)}
        focused={
          props.inspectorTarget?.kind === "update" && props.inspectorTarget.key === key
        }
        removing={props.uninstalling?.key === key}
        skipping={props.skippingKey === key}
        busy={props.busy}
        disableCheck={disableCheck}
        systemMode={props.systemMode}
        onToggleCheck={() => props.onToggleCheck(update)}
        onFocus={() => props.onFocusUpdate(update)}
        onQuickUpdate={() => props.onQuickUpdate(update)}
        onSkip={() => props.onSkip(update)}
      />
    );
  }

  return (
    <>
      <Show when={props.phase === "checking"}>
        <div class="scan-card">
          <div class="scan-head">
            <span class="scan-title">{t("updates.scanning")}</span>
            <span class="scan-percent">{props.checkProgress.percent}%</span>
          </div>
          <div
            class="progress-track"
            role="progressbar"
            aria-label={t("updates.checkingProgressAria")}
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={props.checkProgress.percent}
          >
            <span
              class="progress-fill"
              style={{ width: `${props.checkProgress.percent}%` }}
            />
          </div>
          <span class="scan-stage-label">{progressLabel(props.checkProgress)}…</span>
          <Show when={props.checkStages.length > 0}>
            <div class="scan-log">
              <For each={props.checkStages.slice(-5)}>
                {(stage, index) => (
                  <div
                    class={`scan-log-row${
                      index() === props.checkStages.slice(-5).length - 1 ? " active" : ""
                    }`}
                  >
                    <span>{progressLabel(stage)}</span>
                    <span class="mono">{stage.percent}%</span>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>

      <Show when={props.phase !== "checking"}>
        <Show when={props.hostFiltered.length > 0}>
          <div class="section-bar">
            <span class="section-label">
              {props.systemMode
                ? t("system.section", { count: props.hostFiltered.length })
                : t("updates.hostUpdates", { count: props.hostFiltered.length })}
            </span>
            <Show when={props.hostFiltered.some((update) => !isPendingReboot(update))}>
              <button
                class="btn btn-sm"
                type="button"
                onClick={props.onToggleAllVisible}
              >
                {props.allVisibleSelected ? t("updates.clearSelection") : t("updates.selectAll")}
              </button>
            </Show>
          </div>

          <Show
            when={props.groupMode === "provider"}
            fallback={
              <div class="list-stack">
                <For each={props.hostFiltered}>{(update) => renderRow(update)}</For>
              </div>
            }
          >
            <For each={props.providerGroups}>
              {(group) => {
                const open = () => !props.collapsedProviders.has(group.provider);
                return (
                  <div class="group-card">
                    <div class="group-head">
                      <button
                        class="group-toggle"
                        type="button"
                        aria-expanded={open() ? "true" : "false"}
                        onClick={() => props.onToggleProviderGroup(group.provider)}
                      >
                        <span class={`group-caret${open() ? " open" : ""}`}>
                          <ChevronRight class="icon-svg" aria-hidden="true" />
                        </span>
                        <span class={providerChipClass(group.provider)}>
                          {group.provider}
                        </span>
                        <span class="group-count">{group.updates.length}</span>
                      </button>
                    </div>
                    <Show when={open()}>
                      <div class="group-body">
                        <For each={group.updates}>{(update) => renderRow(update)}</For>
                      </div>
                    </Show>
                  </div>
                );
              }}
            </For>
          </Show>
        </Show>

        <Show when={props.wslGroups.length > 0}>
          <div class="section-bar">
            <span class="section-label">{t("updates.wslDistributions")}</span>
          </div>
          <For each={props.wslGroups}>
            {(group) => {
              const expanded = () => props.expandedDistros.has(group.distro);
              const selectedInGroup = () =>
                group.updates.filter((update) => props.selected.has(keyOf(update))).length;
              return (
                <div class="group-card">
                  <div class="group-head wsl-group-head">
                    <button
                      class="group-toggle wsl-group-toggle"
                      type="button"
                      aria-expanded={expanded() ? "true" : "false"}
                      onClick={() => props.onToggleDistro(group.distro)}
                    >
                      <span class={`group-caret${expanded() ? " open" : ""}`}>
                        <ChevronRight class="icon-svg" aria-hidden="true" />
                      </span>
                      <span class="chip fam-wsl">WSL</span>
                      <span class="group-title">{group.distro}</span>
                      <span class="group-count">{group.updates.length}</span>
                      <span class="group-meta wsl-group-meta">{wslManagers(group)}</span>
                    </button>
                    <div class="group-actions">
                      <button
                        class="btn btn-sm"
                        type="button"
                        disabled={props.busy}
                        onClick={() => props.onInstallWslGroup(group)}
                      >
                        {selectedInGroup() > 0
                          ? t("updates.updateInDistro", {
                              count: selectedInGroup(),
                              distro: group.distro,
                            })
                          : t("updates.updateAllInDistro", { distro: group.distro })}
                      </button>
                      <button
                        class="btn btn-sm btn-danger"
                        type="button"
                        disabled={props.busy}
                        onClick={() => props.onUninstallWslGroup(group)}
                      >
                        {selectedInGroup() > 0
                          ? t("updates.uninstallInDistro", {
                              count: selectedInGroup(),
                              distro: group.distro,
                            })
                          : t("updates.uninstallAllInDistro", { distro: group.distro })}
                      </button>
                    </div>
                  </div>
                  <Show when={expanded()}>
                    <div class="group-body">
                      <For each={group.updates}>
                        {(update) => renderRow(update, update.manager === "pacman")}
                      </For>
                    </div>
                  </Show>
                </div>
              );
            }}
          </For>
        </Show>

        <Show when={props.skipped.length > 0}>
          <div class="group-card">
            <div class="group-head">
              <button
                class="group-toggle"
                type="button"
                aria-expanded={props.skippedOpen ? "true" : "false"}
                onClick={props.onToggleSkipped}
              >
                <span class={`group-caret${props.skippedOpen ? " open" : ""}`}>
                  <ChevronRight class="icon-svg" aria-hidden="true" />
                </span>
                <span class="group-title">{t("updates.skipped")}</span>
                <span class="group-count">{props.skipped.length}</span>
              </button>
            </div>
            <Show when={props.skippedOpen}>
              <div class="group-body">
                <For each={props.skipped}>
                  {(update) => {
                    const key = keyOf(update);
                    const restoring = () => props.restoringKey === key;
                    const focused = () =>
                      props.inspectorTarget?.kind === "skipped" &&
                      props.inspectorTarget.key === key;
                    return (
                      <div class={`item-row${focused() ? " focused" : ""}`}>
                        <button
                          class="row-body"
                          type="button"
                          onClick={() => props.onFocusSkipped(update)}
                        >
                          <AppTile name={update.name} icon={update.icon} size="sm" />
                          <span class="row-info">
                            <span class="row-title-line">
                              <span class="row-name">{update.name}</span>
                              <span class="chip">{providerLabel(update)}</span>
                            </span>
                            <span class="row-sub-line mono">
                              {displayVersion(update.version)} → {displayVersion(update.available)}
                            </span>
                          </span>
                        </button>
                        <button
                          class="btn btn-sm"
                          type="button"
                          disabled={props.busy}
                          aria-busy={restoring() ? "true" : "false"}
                          aria-label={t("update.restoreAria", {
                            name: update.name,
                            version: displayVersion(update.available),
                          })}
                          onClick={() => props.onRestoreSkipped(update)}
                        >
                          <Show when={restoring()} fallback={t("update.restore")}>
                            <span class="spinner" aria-hidden="true">
                              <LoaderCircle class="icon-svg" />
                            </span>
                            {t("update.restoring")}
                          </Show>
                        </button>
                      </div>
                    );
                  }}
                </For>
              </div>
            </Show>
          </div>
        </Show>

        <Show
          when={
            props.phase !== "installing" &&
            props.updates.length === 0 &&
            props.skipped.length === 0 &&
            !props.wslChecking &&
            !props.checkError
          }
        >
          <div class="empty-state">
            <span class="empty-badge">
              <Check class="icon-svg" aria-hidden="true" />
            </span>
            <span class="empty-title">
              {t(props.systemMode ? "system.emptyAll" : "updates.emptyTitle")}
            </span>
            <span class="empty-desc">
              {t(props.systemMode ? "system.emptyDesc" : "updates.emptyDesc")}
            </span>
          </div>
        </Show>

        <Show
          when={
            props.updates.length > 0 &&
            props.hostFiltered.length === 0 &&
            props.wslGroups.length === 0 &&
            !props.checkError
          }
        >
          <div class="empty-state">
            <span class="empty-title">{t("updates.noMatchingTitle")}</span>
            <span class="empty-desc">
              {t("updates.noMatchingDesc", { query: props.query.trim() })}
            </span>
          </div>
        </Show>
      </Show>
    </>
  );
}
