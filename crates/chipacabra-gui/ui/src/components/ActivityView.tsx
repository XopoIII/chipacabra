import { For, Show } from "solid-js";
import Check from "lucide-solid/icons/check";
import Clock from "lucide-solid/icons/clock";
import TriangleAlert from "lucide-solid/icons/triangle-exclamation-point";
import { t } from "../i18n";
import type { Activity, InspectorTarget } from "../types";
import { activityDetail } from "../utils";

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
            <span class="empty-title">{t("activity.emptyTitle")}</span>
            <span class="empty-desc">{t("activity.emptyDesc")}</span>
          </div>
        }
      >
        <div class="section-bar">
          <span class="section-label">
            {t("activity.recentOperations", { count: props.items.length })}
          </span>
          <Show when={props.logPath}>
            {(path) => (
              <button
                class="btn btn-sm"
                type="button"
                onClick={() => props.onRevealPath(path())}
              >
                {t("activity.revealLog")}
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
                        <span class={item.ok ? "row-sub-text" : undefined}>
                          {activityDetail(item)}
                        </span>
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
