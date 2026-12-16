import { useState } from "react";
import type { AccountSummary } from "../../api";
import { usePlatformCaps, useSetSettings, useSettings } from "../../data";
import { LANGUAGES, t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Segmented } from "../../ui/controls";
import { Select } from "../../ui/Field";
import { MacPermissionsList } from "../settings/rows/security";
import { Basics } from "./Basics";
import { Line } from "./parts";
import { advancedActive } from "./rules";

export function SimpleSettings({ accounts, onAdvanced }: { accounts: AccountSummary[]; onAdvanced: () => void }) {
  const settings = useSettings().data;
  const set = useSetSettings();
  const { os } = usePlatformCaps();
  const [who, setWho] = useState<number | null>(null);
  if (!settings) return null;
  const languages: { value: string; label: string; lang?: string }[] = [{ value: "", label: t("settings.themeSystem") }, ...LANGUAGES.map(([value, label]) => ({ value, label, lang: value }))];
  return (
    <main className="scroll page simple-page">
      <div className="simple-column">
        <h1 className="simple-title">{t("app.nav.settings")}</h1>
        <Basics accounts={accounts} only={who} onPick={setWho} />
        <div className="panel simple-lines">
          <Line label={t("settings.theme")} hint={settings.theme === "custom" && t("simple.custom", { value: t("settings.themeCustom") })}>
            <Segmented
              label={t("settings.theme")}
              value={settings.theme}
              options={[{ value: "system", label: t("settings.themeSystem") }, { value: "dark", label: t("settings.themeDark") }, { value: "light", label: t("settings.themeLight") }]}
              onChange={(theme) => set.mutate({ theme })}
            />
          </Line>
          <Line label={t("settings.language")}>
            <Select aria-label={t("settings.language")} value={settings.language} options={languages} onChange={(language) => set.mutate({ language })} />
          </Line>
        </div>
        {os === "macos" && (
          <div className="panel simple-lines">
            <Line label={t("settings.macPermissions")} hint={t("settings.macPermissionsHint")} />
            <div className="px-3.5 pb-3">
              <MacPermissionsList />
            </div>
          </div>
        )}
        <div className="simple-more-card">
          <Line label={t("simple.more")} hint={advancedActive(settings) ? `${t("simple.moreText")} ${t("simple.stillActive")}` : t("simple.moreText")}>
            <Button onClick={onAdvanced}>{t("simple.turnOn")}</Button>
          </Line>
        </div>
      </div>
    </main>
  );
}
