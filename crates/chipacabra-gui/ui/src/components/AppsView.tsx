import { For, Show } from "solid-js";
import Box from "lucide-solid/icons/box";
import type { AppsSubTab, InspectorTarget, UnmanagedView, UpToDateView } from "../types";
import { displayVersion, providerChipClass, upToDateKeyOf } from "../utils";
import { AppTile } from "./AppTile";

export function AppsView(props: {
  subTab: AppsSubTab;
  onSubTabChange: (tab: AppsSubTab) => void;
  upToDate: UpToDateView[];
  unmanaged: UnmanagedView[];
  totalUpToDate: number;
  totalUnmanaged: number;
  inspectorTarget: InspectorTarget | null;
  learning: string | null;
  busy: boolean;
  onFocusUpToDate: (app: UpToDateView) => void;
  onFocusUnmanaged: (app: UnmanagedView) => void;
  onFindSource: (name: string) => void;
}) {
  const showUpToDate = () => props.subTab === "all" || props.subTab === "upToDate";
  const showUnmanaged = () => props.subTab === "all" || props.subTab === "unmanaged";
  const isEmpty = () =>
    (!showUpToDate() || props.upToDate.length === 0) &&
    (!showUnmanaged() || props.unmanaged.length === 0);

  return (
    <>
      <div class="section-bar">
        <div class="segmented" role="tablist" aria-label="Application filter">
          <button
            class={`segment-btn${props.subTab === "all" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "all" ? "true" : "false"}
            onClick={() => props.onSubTabChange("all")}
          >
            All
            <span class="segment-count">{props.totalUpToDate + props.totalUnmanaged}</span>
          </button>
          <button
            class={`segment-btn${props.subTab === "upToDate" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "upToDate" ? "true" : "false"}
            onClick={() => props.onSubTabChange("upToDate")}
          >
            Up to date
            <span class="segment-count">{props.totalUpToDate}</span>
          </button>
          <button
            class={`segment-btn${props.subTab === "unmanaged" ? " active" : ""}`}
            type="button"
            role="tab"
            aria-selected={props.subTab === "unmanaged" ? "true" : "false"}
            onClick={() => props.onSubTabChange("unmanaged")}
          >
            No source
            <span class="segment-count">{props.totalUnmanaged}</span>
          </button>
        </div>
      </div>

      <Show when={showUpToDate() && props.upToDate.length > 0}>
        <div class="section-bar">
          <span class="section-label">Up to date ({props.upToDate.length})</span>
        </div>
        <div class="list-stack">
          <For each={props.upToDate}>
            {(app) => {
              const key = upToDateKeyOf(app);
              const focused = () =>
                props.inspectorTarget?.kind === "upToDate" && props.inspectorTarget.key === key;
              return (
                <div class={`item-row${focused() ? " focused" : ""}`}>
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

      <Show when={showUnmanaged() && props.unmanaged.length > 0}>
        <div class="section-bar">
          <span class="section-label">No update source ({props.unmanaged.length})</span>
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
                        <span class="row-sub-text">{app.reason}</span>
                      </span>
                    </span>
                  </button>
                  <button
                    class="btn btn-sm"
                    type="button"
                    disabled={props.learning !== null || props.busy}
                    onClick={() => props.onFindSource(app.name)}
                  >
                    {props.learning === app.name ? "Searching…" : "Find source"}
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
          <span class="empty-title">No applications shown</span>
          <span class="empty-desc">Try clearing the search query or switching filters.</span>
        </div>
      </Show>
    </>
  );
}
