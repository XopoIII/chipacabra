import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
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
  NO_SOURCE_FILTER,
  displayVersion,
  isLinuxPlatform,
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
  totalWsl: number;
  totalUnmanaged: number;
  inspectorTarget: InspectorTarget | null;
  busy: boolean;
  selectedKeys: Set<string>;
  allSelected: boolean;
  onToggleAppCheck: (app: UpToDateView) => void;
  onToggleAllApps: () => void;
  onFocusUpToDate: (app: UpToDateView) => void;
}) {
  const showUpToDate = () => props.subTab === "all" || props.subTab === "upToDate";
  const showWsl = () => props.subTab === "all" || props.subTab === "wsl";
  const showUnmanaged = () => props.subTab === "all" || props.subTab === "unmanaged";
  const isEmpty = () =>
    (!showUpToDate() || props.upToDate.length === 0) &&
    (!showWsl() || props.wslApps.length === 0) &&
    (!showUnmanaged() || props.unmanaged.length === 0);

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
            <span class="segment-count">
              {props.totalUpToDate + props.totalWsl + props.totalUnmanaged}
            </span>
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
            class={`segment-btn${props.subTab === "wsl" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "wsl" ? "true" : "false"}
            onClick={() => props.onSubTabChange("wsl")}
          >
            {t(isLinuxPlatform() ? "apps.systemTab" : "apps.wslTab")}
            <span class="segment-count">{props.totalWsl}</span>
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

export function AppsDock(props: {
  subTab: AppsSubTab;
  providerFilter: string | null;
  query: string;
  wslApps: WslAppView[];
  unmanaged: UnmanagedView[];
  inspectorTarget: InspectorTarget | null;
  learning: string | null;
  busy: boolean;
  selectedKeys: Set<string>;
  allWslSelected: boolean;
  onToggleWslApp: (app: WslAppView) => void;
  onToggleAllWslApps: () => void;
  onFocusUnmanaged: (app: UnmanagedView) => void;
  onFindSource: (name: string) => void;
}) {
  const [openSection, setOpenSection] = createSignal<"wsl" | "unmanaged" | null>(null);

  const showWsl = () =>
    (props.subTab === "all" || props.subTab === "wsl") && props.wslApps.length > 0;
  const showUnmanaged = () =>
    (props.subTab === "all" || props.subTab === "unmanaged") && props.unmanaged.length > 0;

  const wslList = createMemo(() =>
    [...props.wslApps].sort(
      (left, right) =>
        left.distro.localeCompare(right.distro) || left.name.localeCompare(right.name),
    ),
  );

  createEffect(
    () => ({
      subTab: props.subTab,
      provider: props.providerFilter,
      needle: props.query.trim(),
      wslVisible: showWsl(),
      unmanagedVisible: showUnmanaged(),
    }),
    (state) => {
      const { subTab, provider, needle, wslVisible, unmanagedVisible } = state;
      setOpenSection((current) => {
        if (current === "wsl" && !wslVisible) return null;
        if (current === "unmanaged" && !unmanagedVisible) return null;
        return current;
      });

      if (subTab === "wsl" || provider === "wsl") {
        if (wslVisible) setOpenSection("wsl");
        return;
      }
      if (subTab === "unmanaged" || provider === NO_SOURCE_FILTER) {
        if (unmanagedVisible) setOpenSection("unmanaged");
        return;
      }
      if (subTab === "all" && provider === null && needle) {
        if (wslVisible && !unmanagedVisible) setOpenSection("wsl");
        else if (unmanagedVisible && !wslVisible) setOpenSection("unmanaged");
      }
    },
  );

  return (
    <Show when={showWsl() || showUnmanaged()}>
      <section class="apps-dock">
        <Show when={showWsl()}>
          <div class={`apps-accordion${openSection() === "wsl" ? " open" : ""}`}>
            <div class="apps-accordion-head">
              <button
                class="apps-accordion-toggle"
                type="button"
                aria-expanded={openSection() === "wsl" ? "true" : "false"}
                onClick={() => setOpenSection(openSection() === "wsl" ? null : "wsl")}
              >
                <span class={`group-caret${openSection() === "wsl" ? " open" : ""}`}>
                  <ChevronRight class="icon-svg" aria-hidden="true" />
                </span>
                <span class="group-title">
                  {t(isLinuxPlatform() ? "apps.systemSection" : "apps.wslSection", {
                    count: props.wslApps.length,
                  })}
                </span>
              </button>
              <button
                class="btn btn-sm"
                type="button"
                disabled={props.busy}
                onClick={props.onToggleAllWslApps}
              >
                {props.allWslSelected ? t("apps.clearSelection") : t("apps.selectAll")}
              </button>
            </div>
            <Show when={openSection() === "wsl"}>
              <div class="apps-accordion-body">
                <For each={wslList()}>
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
                              <Show
                                when={app.package.toLowerCase() !== app.name.toLowerCase()}
                              >
                                <span class="row-pkg-id" title={app.package}>
                                  {app.package}
                                </span>
                              </Show>
                            </span>
                            <span class="row-sub-line">
                              <span class="row-sub-text">
                                {app.distro} · {app.manager}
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
        </Show>

        <Show when={showUnmanaged()}>
          <div class={`apps-accordion${openSection() === "unmanaged" ? " open" : ""}`}>
            <div class="apps-accordion-head">
              <button
                class="apps-accordion-toggle"
                type="button"
                aria-expanded={openSection() === "unmanaged" ? "true" : "false"}
                onClick={() =>
                  setOpenSection(openSection() === "unmanaged" ? null : "unmanaged")
                }
              >
                <span class={`group-caret${openSection() === "unmanaged" ? " open" : ""}`}>
                  <ChevronRight class="icon-svg" aria-hidden="true" />
                </span>
                <span class="group-title">
                  {t("apps.unmanagedSection", { count: props.unmanaged.length })}
                </span>
              </button>
            </div>
            <Show when={openSection() === "unmanaged"}>
              <div class="apps-accordion-body">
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
                          {props.learning === app.name
                            ? t("apps.searching")
                            : t("apps.findSource")}
                        </button>
                      </div>
                    );
                  }}
                </For>
              </div>
            </Show>
          </div>
        </Show>
      </section>
    </Show>
  );
}
