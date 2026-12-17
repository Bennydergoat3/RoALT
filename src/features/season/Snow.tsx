import { useEffect, useRef, type CSSProperties } from "react";
import { useFocused } from "../../app/theme";
import { useReducedMotionFlag } from "../../ui/motion/reduced";
import { useSeasonal } from "./season";
import "./snow.css";

const FLAKES = Array.from({ length: 22 }, (_, i) => {
  const r = (n: number) => ((i + 1) * n) % 1;
  const size = `${2 + Math.round(r(0.377) * 3)}px`;
  const fallMs = Number((16 + r(0.271) * 12).toFixed(1)) * 1000;
  const delay = Number((-r(0.733) * 28).toFixed(1)) * 1000;
  const sway = Math.round((r(0.529) - 0.5) * 40);
  const style: CSSProperties = {
    left: `${(r(0.618) * 100).toFixed(1)}%`,
    width: size,
    height: size,
    opacity: Number((0.25 + r(0.913) * 0.35).toFixed(2)),
    animationDuration: `${fallMs}ms`,
    animationDelay: `${delay}ms`,
  };
  const swayKeyframes: Keyframe[] = [{ transform: `translateX(${-sway}px)` }, { transform: `translateX(${sway}px)` }];
  const swing: KeyframeAnimationOptions = { duration: fallMs / 3, delay, iterations: Infinity, direction: "alternate", easing: "ease-in-out" };
  return { style, swayKeyframes, swing };
});

export function SeasonSnow() {
  const seasonal = useSeasonal();
  const focused = useFocused();
  const reduced = useReducedMotionFlag();
  if (!seasonal || reduced) return null;
  return <Snowfall moving={focused} />;
}

let snowCount = 0;

function Snowfall({ moving }: { moving: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const animations = useRef<Animation[]>([]);

  useEffect(() => {
    const flakes = [...box.current!.children] as HTMLElement[];
    animations.current = flakes.map((flake, i) => flake.firstElementChild!.animate(FLAKES[i].swayKeyframes, FLAKES[i].swing));
    return () => animations.current.forEach((a) => a.cancel());
  }, []);

  useEffect(() => {
    for (const a of animations.current) {
      if (moving) a.play();
      else a.pause();
    }
    if (!moving) return;
    if (++snowCount === 1) document.documentElement.dataset.hasSnow = "";
    return () => {
      if (--snowCount === 0) delete document.documentElement.dataset.hasSnow;
    };
  }, [moving]);

  return (
    <div ref={box} className={`season-snow${moving ? "" : " held"}`} aria-hidden="true">
      {FLAKES.map(({ style }, i) => (
        <i key={i} style={style}>
          <b />
        </i>
      ))}
    </div>
  );
}
