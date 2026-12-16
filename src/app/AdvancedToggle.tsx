import { t } from "../i18n";

export function AdvancedToggle({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button type="button" role="switch" className="adv-toggle" aria-checked={on} aria-label={t("simple.advanced")} data-tip={t(on ? "simple.advancedOn" : "simple.advancedOff")} data-tauri-drag-region="false" onClick={() => onChange(!on)}>
      <span className="switch" aria-hidden="true" aria-checked={on} />
      <span className="adv-long">{t("simple.advanced")}</span>
      <span className="adv-short">{t("simple.advancedShort")}</span>
    </button>
  );
}
