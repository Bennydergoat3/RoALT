import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import type { Instance } from "../../api";
import { t } from "../../i18n";
import { useTunerPick } from "../../data";
import type { Tone } from "../../ui/Status";
import { STATE_TONE, STATES } from "../launch/Running";
import type { PreviewFps } from "./previewFps";
import { useThumbnail, type PictureStatus } from "./useThumbnail";

export type Picture = {
  canvas: RefObject<HTMLCanvasElement | null>;
  status: PictureStatus | null;
  painted: boolean;
  ageS: number | null;
  note: string;
};
export type Pill = { tone: Tone; label: string; pulse?: boolean; tip?: string };

export function usePicture(id: string, fps: PreviewFps, covered: RefObject<boolean>): Picture {
  const canvas = useRef<HTMLCanvasElement>(null);
  const measuring = useTunerPick((s) => s.run !== null).data ?? false;
  const { status, painted, ageS } = useThumbnail(id, canvas, measuring && fps > 1 ? 1 : fps, covered);
  const note = status === "minimized" ? t("dashboard.minimized")
    : status === "noWindow" ? t("dashboard.noWindow")
    : status === "pending" ? t("dashboard.waitingPicture")
    : status === "unsupported" ? t(fps === 0 ? "dashboard.previewsOff" : "dashboard.noPreview")
    : "";
  return { canvas, status, painted, ageS, note };
}

export function statePill(i: Instance, closing: boolean, pic: Picture): Pill | null {
  const rejoining = i.relaunching && i.state === "disconnected";
  const advice = i.state === "disconnected" && !i.note ? i.advice : null;
  return closing ? { tone: "neutral", label: t("launch.running.closing"), pulse: true }
    : rejoining ? { tone: "info", label: t("launch.state.rejoining"), pulse: true }
    : i.state !== "inGame" ? { tone: STATE_TONE[i.state], label: STATES[i.state][0], pulse: i.state !== "disconnected", tip: advice?.todo }
    : pic.painted && pic.note ? { tone: "neutral", label: pic.note, tip: pic.status === "minimized" ? t("dashboard.lastPictureHint") : undefined }
    : pic.ageS !== null ? { tone: "neutral", label: t("dashboard.pictureAge", { s: pic.ageS }), tip: t("dashboard.pictureAgeHint") }
    : null;
}

let homePicCount = 0;

export function ClientPicture({ pic, onShow, children }: { pic: Picture; onShow: () => void; children?: ReactNode }) {
  useEffect(() => {
    if (++homePicCount === 1) document.documentElement.dataset.hasHomePic = "";
    return () => {
      if (--homePicCount === 0) delete document.documentElement.dataset.hasHomePic;
    };
  }, []);
  return (
    <div
      className="home-pic"
      data-painted={pic.painted || undefined}
      data-dim={(pic.painted && (!!pic.note || pic.ageS !== null)) || undefined}
      onClick={(e) => {
        if (e.detail < 2 && !(e.target as Element).closest("button")) onShow();
      }}
    >
      <canvas ref={pic.canvas} aria-hidden="true" />
      {!pic.painted && (
        <span className="home-pic-wait" data-breathe={pic.status === null || pic.status === "pending" || pic.status === "noWindow" || undefined}>
          {pic.note}
        </span>
      )}
      {children}
    </div>
  );
}
