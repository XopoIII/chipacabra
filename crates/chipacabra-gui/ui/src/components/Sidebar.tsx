import { Show } from "solid-js";
import ActivityIcon from "lucide-solid/icons/activity";
import CircleArrowUp from "lucide-solid/icons/circle-arrow-up";
import Box from "lucide-solid/icons/box";
import Cpu from "lucide-solid/icons/cpu";
import LoaderCircle from "lucide-solid/icons/loader-circle";
import Settings from "lucide-solid/icons/settings";
import Sparkles from "lucide-solid/icons/sparkles";
import Undo2 from "lucide-solid/icons/undo-2";
import { t, type TranslationKey } from "../i18n";
import type { CheckProgress, DoctorCheck, IconColor, NavTab, QuarantineEntry } from "../types";
import { formatBytes, progressLabel, resolveText } from "../utils";
import { BrandMark } from "./BrandMark";

export function Sidebar(props: {
  iconColor: IconColor;
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  updatesCount: number;
  systemCount: number;
  appsCount: number;
  leftoversCount: number;
  leftoverBytes: number;
  activityCount: number;
  wslChecking: boolean;
  wslProgress: CheckProgress;
  wslDetailsOpen: boolean;
  onOpenWslDetails: () => void;
  quarantine: QuarantineEntry[];
  busy: boolean;
  onUndoLast: () => void;
  doctorChecks: DoctorCheck[];
  doctorOpen: boolean;
  onOpenDoctor: () => void;
  onOpenSettings: () => void;
}) {
  const doctorState = () => {
    if (props.doctorChecks.some((check) => check.status === "fail")) return "bad";
    if (props.doctorChecks.some((check) => check.status === "warn")) return "warn";
    return "ok";
  };

  const doctorStatusLabel = () => {
    const state = doctorState();
    return t(state === "bad" ? "doctor.status.fail" : state === "warn" ? "doctor.status.warn" : "doctor.status.ok");
  };

  const doctorCheckLabel = (check: DoctorCheck) => resolveText(check.labelMessage, check.label);

  const doctorCheckDetail = (check: DoctorCheck) => resolveText(check.detailMessage, check.detail);

  const latestQuarantine = () => props.quarantine[props.quarantine.length - 1];

  return (
    <aside class="rail" aria-label={t("nav.aria")}>
      <div class="brand">
        <span class="brand-mark" aria-hidden="true">
          <BrandMark color={props.iconColor} size={28} badge />
        </span>
        <span class="brand-text">
          <span class="brand-name">chipacabra</span>
          <span class="brand-sub">v0.22.0</span>
        </span>
      </div>

      <nav class="nav-list">
        <button
          class={`nav-item${props.activeTab === "updates" ? " active" : ""}`}
          type="button"
          aria-current={props.activeTab === "updates" ? "page" : undefined}
          onClick={() => props.onSelectTab("updates")}
        >
          <span class="nav-icon">
            <CircleArrowUp class="icon-svg" aria-hidden="true" />
          </span>
          <span class="nav-label">{t("nav.updates")}</span>
          <span class={`nav-badge${props.updatesCount > 0 ? " accent" : ""}`}>
            {props.updatesCount}
          </span>
        </button>

        <button
          class={`nav-item${props.activeTab === "system" ? " active" : ""}`}
          type="button"
          aria-current={props.activeTab === "system" ? "page" : undefined}
          onClick={() => props.onSelectTab("system")}
        >
          <span class="nav-icon">
            <Cpu class="icon-svg" aria-hidden="true" />
          </span>
          <span class="nav-label">{t("nav.system")}</span>
          <span class={`nav-badge${props.systemCount > 0 ? " accent" : ""}`}>
            {props.systemCount}
          </span>
        </button>

        <button
          class={`nav-item${props.activeTab === "apps" ? " active" : ""}`}
          type="button"
          aria-current={props.activeTab === "apps" ? "page" : undefined}
          onClick={() => props.onSelectTab("apps")}
        >
          <span class="nav-icon">
            <Box class="icon-svg" aria-hidden="true" />
          </span>
          <span class="nav-label">{t("nav.apps")}</span>
          <span class="nav-badge">{props.appsCount}</span>
        </button>

        <button
          class={`nav-item${props.activeTab === "cleanup" ? " active" : ""}`}
          type="button"
          aria-current={props.activeTab === "cleanup" ? "page" : undefined}
          onClick={() => props.onSelectTab("cleanup")}
        >
          <span class="nav-icon">
            <Sparkles class="icon-svg" aria-hidden="true" />
          </span>
          <span class="nav-label">{t("nav.cleanup")}</span>
          <span class={`nav-badge${props.leftoversCount > 0 ? " warn" : ""}`}>
            {props.leftoverBytes > 0 ? formatBytes(props.leftoverBytes) : props.leftoversCount}
          </span>
        </button>

        <button
          class={`nav-item${props.activeTab === "activity" ? " active" : ""}`}
          type="button"
          aria-current={props.activeTab === "activity" ? "page" : undefined}
          onClick={() => props.onSelectTab("activity")}
        >
          <span class="nav-icon">
            <ActivityIcon class="icon-svg" aria-hidden="true" />
          </span>
          <span class="nav-label">{t("nav.activity")}</span>
          <span class="nav-badge">{props.activityCount}</span>
        </button>
      </nav>

      <div class="rail-spacer" />

      <div class="rail-footer">
        <Show when={props.wslChecking}>
          <button
            class="rail-action"
            type="button"
            aria-label={t("nav.wslProgressAria", { percent: props.wslProgress.percent })}
            title={t("nav.wslProgressTitle", {
              label: progressLabel(props.wslProgress),
              percent: props.wslProgress.percent,
            })}
            aria-haspopup="dialog"
            aria-expanded={props.wslDetailsOpen ? "true" : "false"}
            onClick={props.onOpenWslDetails}
          >
            <span class="rail-action-icon spinner" aria-hidden="true">
              <LoaderCircle class="icon-svg" />
            </span>
            <span class="rail-action-text">{t("nav.wslScan")}</span>
            <span class="rail-action-meta">{props.wslProgress.percent}%</span>
          </button>
        </Show>

        <Show when={props.quarantine.length > 0}>
          <button
            class="rail-action undo-rail"
            type="button"
            aria-label={t("nav.undoLastAria")}
            title={t("nav.undoTitle", { label: latestQuarantine()?.label ?? "" })}
            disabled={props.busy}
            onClick={props.onUndoLast}
          >
            <span class="rail-action-icon">
              <Undo2 class="icon-svg" aria-hidden="true" />
            </span>
            <span class="rail-action-text">{t("nav.undoCleanup")}</span>
          </button>
        </Show>

        <Show when={props.doctorChecks.length > 0}>
          <button
            class="rail-action"
            type="button"
            aria-label={t("nav.doctorAria")}
            aria-haspopup="dialog"
            aria-expanded={props.doctorOpen ? "true" : "false"}
            title={props.doctorChecks
              .map((check) => {
                const status = t(`doctor.status.${check.status}` as TranslationKey);
                return `${status.toUpperCase()}: ${doctorCheckLabel(check)}: ${doctorCheckDetail(check)}`;
              })
              .join("\n")}
            onClick={props.onOpenDoctor}
          >
            <span class="rail-action-icon">
              <span
                class={`doctor-dot${doctorState() === "ok" ? "" : ` ${doctorState()}`}`}
              />
            </span>
            <span class="rail-action-text">{t("nav.doctor")}</span>
            <span class="rail-action-meta">{doctorStatusLabel()}</span>
          </button>
        </Show>

        <button
          class="rail-action"
          type="button"
          aria-label={t("nav.settings")}
          title={t("nav.settings")}
          onClick={props.onOpenSettings}
        >
          <span class="rail-action-icon">
            <Settings class="icon-svg" aria-hidden="true" />
          </span>
          <span class="rail-action-text">{t("nav.settings")}</span>
        </button>
      </div>
    </aside>
  );
}
