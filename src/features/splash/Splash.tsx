import { useEffect, useState } from "react";
import { api } from "../../api";
import { seasonalAtStart } from "../season/season";
import { appReady, setSplashPhase, type SplashPhase } from "./phase";
import { Flake, SnowCap, Snowfall } from "./Winter";
import "./splash.css";

const SETTLED_MS = 0;
const LATEST_LEAVE_MS = 1200;
const FADE_BEFORE_GROW_MS = 0;
const KEY = "roalt.splash";

const TILE =
  "M8.5 7.5h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-6a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z M10.7 10.3h1.6a.4.4 0 0 1 .4.4v1.6a.4.4 0 0 1-.4.4h-1.6a.4.4 0 0 1-.4-.4v-1.6a.4.4 0 0 1 .4-.4z";

function Tile({ className, fill }: { className: string; fill: string }) {
  return (
    <svg className={className} width="120" height="120" viewBox="0 0 18 18" aria-hidden="true">
      <path transform="rotate(15 11.5 11.5)" fillRule="evenodd" fill={fill} d={TILE} />
    </svg>
  );
}

function seen() {
  if (import.meta.env.DEV && new URLSearchParams(location.search).has("splash")) return false;
  if ((window as { __ROALT_SKIP_SPLASH?: boolean }).__ROALT_SKIP_SPLASH) return true;
  try {
    return sessionStorage.getItem(KEY) !== null;
  } catch {
    return false;
  }
}

const FIRST: SplashPhase = seen() ? "gone" : "play";
setSplashPhase(FIRST);

export function Splash() {
  const [state, setState] = useState<SplashPhase>(FIRST);
  const [leaving, setLeaving] = useState(false);

  useEffect(() => setSplashPhase(state), [state]);

  useEffect(() => {
    if (state !== "play") return;
    const grow = () => {
      try {
        sessionStorage.setItem(KEY, "1");
      } catch {
      }
      api.splashDone().finally(() => setState("out"));
    };
    let left = false;
    let growTimer: ReturnType<typeof setTimeout> | undefined;
    const leave = () => {
      if (left) return;
      left = true;
      setLeaving(true);
      growTimer = setTimeout(grow, FADE_BEFORE_GROW_MS);
    };
    const settled = setTimeout(() => void appReady.then(leave), SETTLED_MS);
    const latest = setTimeout(leave, LATEST_LEAVE_MS);
    return () => {
      left = true;
      clearTimeout(settled);
      clearTimeout(latest);
      clearTimeout(growTimer);
    };
  }, [state]);

  if (state === "gone") return null;
  return (
    <div
      className={`splash ${seasonalAtStart ? "winter" : ""} ${leaving ? "leaving" : ""} ${state === "out" ? "out" : ""}`}
      data-tauri-drag-region
      onTransitionEnd={(e) => e.target === e.currentTarget && setState("gone")}
      aria-hidden="true"
    >
      {seasonalAtStart && <Snowfall />}
      <div className="mark" data-tauri-drag-region>
        <div className="logo">
          {seasonalAtStart ? <Flake /> : <div className="cube" />}
          <div className="tile">
            <Tile className="red" fill={seasonalAtStart ? "#5AA9FF" : "#ff2a4d"} />
            <Tile className="cyan" fill={seasonalAtStart ? "#BFF4FF" : "#22e8ff"} />
            <Tile className="core" fill="#949494" />
            <Tile className="slice-a" fill="#ededed" />
            <Tile className="slice-b" fill={seasonalAtStart ? "#9FE7FF" : "#22e8ff"} />
            {seasonalAtStart && <SnowCap />}
          </div>
        </div>
      </div>
      <div className="mark">
        <div className="word">
          <b>ROALT</b>
          <span>v{import.meta.env.APP_VERSION}</span>
        </div>
      </div>
      <div className="scan" />
    </div>
  );
}
