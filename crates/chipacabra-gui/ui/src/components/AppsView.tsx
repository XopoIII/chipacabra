import { For, Show, createMemo, createSignal } from "solid-js";
import Box from "lucide-solid/icons/box";
import Check from "lucide-solid/icons/check";
import ChevronRight from "lucide-solid/icons/chevron-right";
import { t } from "../i18n";
import type {
  AppsSubTab,
  InspectorTarget,
  UnmanagedView,
  UpToDateView,
  WslAppView,
} from "../types";
import {
  displayVersion,
  providerChipClass,
  resolveText,
  upToDateKeyOf,
} from "../utils";
import { AppTile } from "./AppTile";

export function AppsView(props: {
  subTab: AppsSubTab;
  onSubTabChange: (tab: AppsSubTab) => void;
  upToDate: UpToDateView[];
  unmanaged: UnmanagedView[];
  wslApps: WslAppView[];
  totalUpToDate: number;
  totalUnmanaged: number;
  inspectorTarget: InspectorTarget | null;
  learning: string | null;
  busy: boolean;
  selectedKeys: Set<string>;
  allSelected: boolean;
  allWslSelected: boolean;
  onToggleAppCheck: (app: UpToDateView) => void;
  onToggleAllApps: () => void;
  onToggleWslApp: (app: WslAppView) => void;
  onToggleAllWslApps: () => void;
  onFocusUpToDate: (app: UpToDateView) => void;
  onFocusUnmanaged: (app: UnmanagedView) => void;
  onFindSource: (name: string) => void;
}) {
  const showUpToDate = () => props.subTab === "all" || props.subTab === "upToDate";
  const showUnmanaged = () => props.subTab === "all" || props.subTab === "unmanaged";
  const isEmpty = () =>
    (!showUpToDate() || (props.upToDate.length === 0 && props.wslApps.length === 0)) &&
    (!showUnmanaged() || props.unmanaged.length === 0);
  const [expandedDistros, setExpandedDistros] = createSignal<Set<string>>(new Set());
  const wslGroups = createMemo(() => {
    const map = new Map<string, WslAppView[]>();
    for (const app of props.wslApps) {
      const list = map.get(app.distro) ?? [];
      list.push(app);
      map.set(app.distro, list);
    }
    return [...map.entries()]
      .sort(([left], [right]) => left.localeCompare(right))
      .map(([distro, apps]) => ({ distro, apps }));
  });
  function toggleDistro(distro: string) {
    setExpandedDistros((previous) => {
      const next = new Set(previous);
      if (next.has(distro)) next.delete(distro);
      else next.add(distro);
      return next;
    });
  }

  return (
    <>
      <div class="section-bar">
        <div class="segmented" role="tablist" aria-label={t("apps.filterAria")}>
          <button
            class={`segment-btn${props.subTab === "all" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "all" ? "true" : "false"}
            onClick={() => props.onSubTabChange("all")}
          >
            {t("apps.all")}
            <span class="segment-count">{props.totalUpToDate + props.totalUnmanaged}</span>
          </button>
          <button
            class={`segment-btn${props.subTab === "upToDate" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "upToDate" ? "true" : "false"}
            onClick={() => props.onSubTabChange("upToDate")}
          >
            {t("apps.upToDateTab")}
            <span class="segment-count">{props.totalUpToDate}</span>
          </button>
          <button
            class={`segment-btn${props.subTab === "unmanaged" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "unmanaged" ? "true" : "false"}
            onClick={() => props.onSubTabChange("unmanaged")}
          >
            {t("apps.noSourceTab")}
            <span class="segment-count">{props.totalUnmanaged}</span>
          </button>
        </div>
      </div>

      <Show when={showUpToDate() && props.upToDate.length > 0}>
        <div class="section-bar">
          <span class="section-label">
            {t("apps.upToDateSection", { count: props.upToDate.length })}
          </span>
          <button
            class="btn btn-sm"
            type="button"
            disabled={props.busy}
            onClick={props.onToggleAllApps}
          >
            {props.allSelected ? t("apps.clearSelection") : t("apps.selectAll")}
          </button>
        </div>
        <div class="list-stack">
          <For each={props.upToDate}>
            {(app) => {
              const key = upToDateKeyOf(app);
              const focused = () =>
                props.inspectorTarget?.kind === "upToDate" && props.inspectorTarget.key === key;
              const checked = () => props.selectedKeys.has(key);
              return (
                <div
                  class={`item-row${focused() ? " focused" : ""}${checked() ? " checked" : ""}`}
                >
                  <button
                    class={`row-check${checked() ? " checked" : ""}`}
                    type="button"
                    role="checkbox"
                    aria-checked={checked() ? "true" : "false"}
                    aria-label={t("apps.selectAria", { name: app.name })}
                    disabled={props.busy}
                    onClick={() => props.onToggleAppCheck(app)}
                  >
                    <Check class="icon-svg" aria-hidden="true" />
                  </button>
                  <button
                    class="row-body"
                    type="button"
                    aria-pressed={focused() ? "true" : "false"}
                    onClick={() => props.onFocusUpToDate(app)}
                  >
                    <AppTile name={app.name} icon={app.icon} size="md" />
                    <span class="row-info">
                      <span class="row-title-line">
                        <span class="row-name" title={app.name}>
                          {app.name}
                        </span>
                      </span>
                      <span class="row-sub-line">
                        <span class={providerChipClass(app.provider)}>{app.provider}</span>
                        <Show
                          when={
                            app.source &&
                            app.source.toLowerCase() !== app.name.toLowerCase()
                          }
                        >
                          <span class="row-sub-text mono">{app.source}</span>
                        </Show>
                      </span>
                    </span>
                    <span class="ver-col">
                      <span class="chip fresh">{displayVersion(app.version)}</span>
                    </span>
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </Show>

      <Show when={showUpToDate() && props.wslApps.length > 0}>
        <div class="section-bar">
          <span class="section-label">
            {t("apps.wslSection", { count: props.wslApps.length })}
          </span>
          <button
            class="btn btn-sm"
            type="button"
            disabled={props.busy}
            onClick={props.onToggleAllWslApps}
          >
            {props.allWslSelected ? t("apps.clearSelection") : t("apps.selectAll")}
          </button>
        </div>
        <div class="list-stack">
          <For each={wslGroups()}>
            {(group) => {
              const expanded = () => expandedDistros().has(group.distro);
              return (
                <div class="group-card">
                  <div class="group-head">
                    <button
                      class="group-toggle"
                      type="button"
                      aria-expanded={expanded() ? "true" : "false"}
                      onClick={() => toggleDistro(group.distro)}
                    >
                      <span class={`group-caret${expanded() ? " open" : ""}`}>
                        <ChevronRight class="icon-svg" aria-hidden="true" />
                      </span>
                      <span class="chip fam-wsl">WSL</span>
                      <span class="group-title">{group.distro}</span>
                      <span class="group-count">{group.apps.length}</span>
                    </button>
                  </div>
                  <Show when={expanded()}>
                    <div class="group-body">
                      <For each={group.apps}>
                        {(app) => {
                          const checked = () => props.selectedKeys.has(app.key);
                          return (
                            <div class={`item-row${checked() ? " checked" : ""}`}>
                              <button
                                class={`row-check${checked() ? " checked" : ""}`}
                                type="button"
                                role="checkbox"
                                aria-checked={checked() ? "true" : "false"}
                                aria-label={t("apps.selectAria", { name: app.name })}
                                disabled={props.busy}
                                onClick={() => props.onToggleWslApp(app)}
                              >
                                <Check class="icon-svg" aria-hidden="true" />
                              </button>
                              <div class="row-body">
                                <AppTile name={app.name} icon={null} size="md" />
                                <span class="row-info">
                                  <span class="row-title-line">
                                    <span class="row-name" title={app.name}>
                                      {app.name}
                                    </span>
                                    <Show when={app.package.toLowerCase() !== app.name.toLowerCase()}>
                                      <span class="row-pkg-id" title={app.package}>
                                        {app.package}
                                      </span>
                                    </Show>
                                  </span>
                                  <span class="row-sub-line">
                                    <span class="row-sub-text">
                                      {app.manager}
                                      {app.target ? ` · ${app.target}` : ""}
                                    </span>
                                  </span>
                                </span>
                                <span class="ver-col">
                                  <span class="chip fresh">{displayVersion(app.version)}</span>
                                  <Show when={app.available}>
                                    {(available) => (
                                      <span class="chip accent">
                                        → {displayVersion(available())}
                                      </span>
                                    )}
                                  </Show>
                                </span>
                              </div>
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

      <Show when={showUnmanaged() && props.unmanaged.length > 0}>
        <div class="section-bar">
          <span class="section-label">
            {t("apps.unmanagedSection", { count: props.unmanaged.length })}
          </span>
        </div>
        <div class="list-stack">
          <For each={props.unmanaged}>
            {(app) => {
              const focused = () =>
                props.inspectorTarget?.kind === "unmanaged" &&
                props.inspectorTarget.name === app.name;
              return (
                <div class={`item-row${focused() ? " focused" : ""}`}>
                  <button
                    class="row-body"
                    type="button"
                    aria-pressed={focused() ? "true" : "false"}
                    onClick={() => props.onFocusUnmanaged(app)}
                  >
                    <AppTile name={app.name} icon={app.icon} size="md" />
                    <span class="row-info">
                      <span class="row-title-line">
                        <span class="row-name">{app.name}</span>
                        <Show when={app.version}>
                          {(ver) => <span class="chip">{displayVersion(ver())}</span>}
                        </Show>
                      </span>
                      <span class="row-sub-line">
                        <span class="row-sub-text">
                          {resolveText(app.reasonMessage, app.reason)}
                        </span>
                      </span>
                    </span>
                  </button>
                  <button
                    class="btn btn-sm"
                    type="button"
                    disabled={props.learning !== null || props.busy}
                    onClick={() => props.onFindSource(app.name)}
                  >
                    {props.learning === app.name ? t("apps.searching") : t("apps.findSource")}
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </Show>

      <Show when={isEmpty()}>
        <div class="empty-state">
          <span class="empty-badge neutral">
            <Box class="icon-svg" aria-hidden="true" />
          </span>
          <span class="empty-title">{t("apps.emptyTitle")}</span>
          <span class="empty-desc">{t("apps.emptyDesc")}</span>
        </div>
      </Show>
    </>
  );
}
