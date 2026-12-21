import { For, Show } from "solid-js";
import Check from "lucide-solid/icons/check";
import Clock from "lucide-solid/icons/clock";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import type { Activity, InspectorTarget } from "../types";

export function ActivityView(props: {
  items: Activity[];
  logPath: string | null;
  inspectorTarget: InspectorTarget | null;
  onFocus: (item: Activity) => void;
  onRevealPath: (path: string) => void;
}) {
  return (
    <>
      <Show
        when={props.items.length > 0}
        fallback={
          <div class="empty-state">
            <span class="empty-badge neutral">
              <Clock class="icon-svg" aria-hidden="true" />
            </span>
            <span class="empty-title">No recent activity</span>
            <span class="empty-desc">
              Installs, uninstalls, skipped versions and cleanups will appear here.
            </span>
          </div>
        }
      >
        <div class="section-bar">
          <span class="section-label">Recent operations ({props.items.length})</span>
          <Show when={props.logPath}>
            {(path) => (
              <button
                class="btn btn-sm"
                type="button"
                onClick={() => props.onRevealPath(path())}
              >
                Reveal log
              </button>
            )}
          </Show>
        </div>

        <div class="list-stack">
          <For each={props.items}>
            {(item) => {
              const focused = () =>
                props.inspectorTarget?.kind === "activity" && props.inspectorTarget.id === item.id;
              return (
                <div class={`item-row${focused() ? " focused" : ""}`}>
                  <button
                    class="row-body"
                    type="button"
                    aria-pressed={focused() ? "true" : "false"}
                    onClick={() => props.onFocus(item)}
                  >
                    <span class={`activity-row-status${item.ok ? "" : " failed"}`}>
                      <Show
                        when={item.ok}
                        fallback={<TriangleAlert class="icon-svg" aria-hidden="true" />}
                      >
                        <Check class="icon-svg" aria-hidden="true" />
                      </Show>
                    </span>
                    <span class="row-info">
                      <span class="row-title-line">
                        <span class="row-name">{item.name}</span>
                      </span>
                      <span
                        class={`row-sub-line${item.ok ? "" : " activity-detail-failed"}`}
                      >
                        <span class={item.ok ? "row-sub-text" : undefined}>{item.detail}</span>
                      </span>
                    </span>
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </Show>
    </>
  );
}
