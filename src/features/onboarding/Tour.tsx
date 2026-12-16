import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { requestNavigation, type View } from "../../app/navigation";
import { t, type Key } from "../../i18n";
import { Button } from "../../ui/Button";
import { flash } from "../../ui/flash";
import { prefersReducedMotion } from "../../ui/motion";

type Stop = { tile: string; view: View; title: Key; text: Key };
const STOPS: Stop[] = [
  { tile: '.island [data-section="home"]', view: "dashboard", title: "onboarding.tour.homeTitle", text: "onboarding.tour.homeText" },
  { tile: '.island [data-section="play"]', view: "launch", title: "onboarding.tour.playTitle", text: "onboarding.tour.playText" },
  { tile: '.island [data-section="accounts"]', view: "accounts", title: "onboarding.tour.accountsTitle", text: "onboarding.tour.accountsText" },
  { tile: '.island [data-section="settings"]', view: "settings", title: "onboarding.tour.settingsTitle", text: "onboarding.tour.settingsText" },
];

const SIMPLE_STOPS: Stop[] = [
  { tile: '.island [data-section="play"]', view: "launch", title: "app.nav.launch", text: "simple.tourPlay" },
  { tile: '.island [data-section="running"]', view: "dashboard", title: "simple.running", text: "simple.tourRunning" },
  { tile: '.island [data-section="settings"]', view: "settings", title: "app.nav.settings", text: "simple.tourSettings" },
  { tile: ".adv-toggle", view: "launch", title: "simple.advanced", text: "simple.tourAdvanced" },
];

export function Tour({ simple, onClose }: { simple: boolean; onClose: () => void }) {
  const stops = simple ? SIMPLE_STOPS : STOPS;
  const [at, setAt] = useState(0);
  const bubble = useRef<HTMLDivElement>(null);
  const stop = stops[at];
  const last = at === stops.length - 1;

  useLayoutEffect(() => {
    requestNavigation(stop.view);
    const tile = document.querySelector<HTMLElement>(stop.tile);
    tile?.style.setProperty("anchor-name", "--tour");
    const pill = tile?.querySelector<HTMLElement>(".island-item") ?? tile;
    if (pill) flash(pill, prefersReducedMotion());
    if (!bubble.current?.matches(":popover-open")) bubble.current?.showPopover();
    const focus = () => bubble.current?.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    focus();
    const again = setTimeout(focus, 400);
    return () => {
      clearTimeout(again);
      tile?.style.removeProperty("anchor-name");
    };
  }, [stop]);

  useEffect(() => {
    const keys = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [onClose]);

  return (
    <div ref={bubble} popover="manual" role="dialog" aria-labelledby="onb-tour-title" className="menu onb-tour">
      <p className="text-[12px] text-fg-3">{t("onboarding.tour.count", { n: at + 1, total: stops.length })}</p>
      <h3 id="onb-tour-title" className="onb-title">{t(stop.title)}</h3>
      <p className="text-fg-2 text-[13px]">{t(stop.text)}</p>
      <div className="flex justify-end gap-2 pt-2">
        {at > 0 && <Button size="md" variant="ghost" onClick={() => setAt(at - 1)}>{t("onboarding.back")}</Button>}
        <Button size="md" variant="primary" data-autofocus onClick={() => (last ? onClose() : setAt(at + 1))}>
          {last ? t("common.done") : t("onboarding.next")}
        </Button>
      </div>
    </div>
  );
}
