import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { api, type Instance, type VaultStatus } from "../../api";
import { getCachedCaps } from "../../app/platform";
import { qk, queryClient } from "../../data";
import { isRunning } from "../launch/Running";
import type { PreviewFps } from "./previewFps";
import { showWindowThumb } from "./windowThumbs";

const HIDDEN_MS = 500;

const PICTURES_PER_SECOND = 20;
const UNFOCUSED_MS = 1000;
const STILL_MS = 10_000;
const STALE_MS = 3000;
const STATUSES = ["live", "minimized", "noWindow", "pending", "unsupported"] as const;
export type PictureStatus = (typeof STATUSES)[number];
let cardsInView = 0;

const lastFrames = new Map<string, ImageData>();
const KEPT_PIXELS = 8_000_000;
function keepFrame(id: string, frame: ImageData) {
  lastFrames.delete(id);
  lastFrames.set(id, frame);
  let pixels = 0;
  for (const f of lastFrames.values()) pixels += f.width * f.height;
  for (const [old, f] of lastFrames) {
    if (pixels <= KEPT_PIXELS) break;
    lastFrames.delete(old);
    pixels -= f.width * f.height;
  }
}
const vaultLocked = () => !!queryClient.getQueryData<VaultStatus>(qk.vault)?.locked;
const stillRunning = (id: string) => !!queryClient.getQueryData<Instance[]>(qk.instances)?.some((i) => i.id === id && isRunning(i));
queryClient.getQueryCache().subscribe((e) => {
  if (e.type !== "updated" || !lastFrames.size) return;
  const key = e.query.queryKey[0];
  if (key === qk.vault[0] && vaultLocked()) lastFrames.clear();
  if (key !== qk.instances[0]) return;
  const list = e.query.state.data as Instance[] | undefined;
  if (!list) return;
  const running = new Set(list.filter(isRunning).map((i) => i.id));
  for (const id of lastFrames.keys()) if (!running.has(id)) lastFrames.delete(id);
});

const STATUS_MS = 1000;

export function useThumbnail(id: string, canvas: RefObject<HTMLCanvasElement | null>, fps: PreviewFps, covered: RefObject<boolean>) {
  const [status, setStatus] = useState<PictureStatus | null>(null);
  const [painted, setPainted] = useState(() => lastFrames.has(id));
  const [ageS, setAgeS] = useState<number | null>(null);
  const latestFrame = useRef<ImageData | null>(null);
  useLayoutEffect(() => {
    const last = lastFrames.get(id);
    const el = canvas.current;
    if (last && el) {
      el.width = last.width;
      el.height = last.height;
      el.getContext("2d")?.putImageData(last, 0, 0);
      latestFrame.current = last;
    }
    lastFrames.delete(id);
    return () => {
      const frame = latestFrame.current;
      latestFrame.current = null;
      if (frame && !vaultLocked() && stillRunning(id)) keepFrame(id, frame);
    };
  }, [id, canvas]);
  useEffect(() => {
    let stop = false;
    let timer: number | undefined;
    let known = 0;
    let wasVisible = false;
    let askingSince = 0;
    let wasLive = false;
    let stillAt = -Infinity;
    let thumb: (() => void) | null = null;
    let inView = true;
    cardsInView++;
    const seen = new IntersectionObserver((entries) => {
      const now = entries[entries.length - 1].isIntersecting;
      if (now !== inView) cardsInView += now ? 1 : -1;
      inView = now;
    });
    if (canvas.current) seen.observe(canvas.current);
    const tick = async () => {
      const started = performance.now();
      const el = canvas.current;
      const visible = document.visibilityState === "visible" && inView;
      if (visible && !wasVisible) askingSince = started;
      wasVisible = visible;
      if (el && visible) {
        try {
          const still = fps > 0 || started - stillAt >= STILL_MS;
          if (fps === 0 && still) stillAt = started;
          const width = Math.min(fps <= 5 ? 480 : 960, Math.max(320, Math.round(el.clientWidth * devicePixelRatio)));
          const buf = await api.instanceThumbnail(id, still ? width : 0, known);
          if (stop) return;
          const head = new DataView(buf);
          const [w, h, code, age] = [head.getUint32(0, true), head.getUint32(4, true), head.getUint32(8, true), head.getUint32(20, true)];
          if (buf.byteLength > 24) {
            // Setting a canvas's size clears it and reallocates.
            if (el.width !== w) el.width = w;
            if (el.height !== h) el.height = h;
            const frame = new ImageData(new Uint8ClampedArray(buf, 24, w * h * 4), w, h);
            el.getContext("2d")?.putImageData(frame, 0, 0);
            latestFrame.current = frame;
            known = head.getUint32(16, true);
            setPainted(true);
          }
          // Capture would get Windows' yellow frame here: Windows draws the window instead.
          const byWindows = getCachedCaps().overlayThumbs && STATUSES[code] === "unsupported" && fps > 0;
          if (byWindows && !thumb) {
            const tile = el.closest(".tile");
            thumb = showWindowThumb(id, el.parentElement ?? el, () => !!covered.current || !!tile?.matches(":hover, :focus-within"));
            setPainted(true);
          } else if (!byWindows && thumb) {
            thumb();
            thumb = null;
          }
          setStatus(byWindows ? "live" : STATUSES[code]);
          const live = STATUSES[code] === "live";
          if (live && !wasLive) askingSince = performance.now();
          wasLive = live;
          setAgeS(fps > 0 && live && age >= STALE_MS && performance.now() - askingSince >= STALE_MS ? Math.floor(age / 1000) : null);
        } catch {
        }
      }
      const asked = thumb || fps === 0 ? STATUS_MS : Math.max(1000 / fps, (cardsInView * 1000) / PICTURES_PER_SECOND);
      const delay = document.hasFocus() ? asked : Math.max(asked, UNFOCUSED_MS);
      if (!stop) timer = window.setTimeout(tick, visible ? Math.max(0, delay - (performance.now() - started)) : HIDDEN_MS);
    };
    void tick();
    return () => {
      stop = true;
      clearTimeout(timer);
      thumb?.();
      seen.disconnect();
      if (inView) cardsInView--;
    };
  }, [id, canvas, fps, covered]);
  return { status, painted, ageS };
}
