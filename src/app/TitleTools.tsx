import type { VaultMode } from "../api";
import { usePlatformOs } from "./platform";
import { t } from "../i18n";
import { IconButton } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { IconSwap } from "../ui/motion";
import { RemoteBadge } from "../features/remote/RemoteBadge";

export function TitleTools({ dark, onRefresh, onToggleTheme, sideTabs, onToggleTabs, streamer, onToggleStreamer, onLock, vaultMode }: {
  dark: boolean;
  onRefresh?: () => void;
  onToggleTheme?: () => void;
  sideTabs?: boolean;
  onToggleTabs?: () => void;
  streamer?: boolean;
  onToggleStreamer?: () => void;
  onLock?: () => void;
  vaultMode?: VaultMode;
}) {
  const os = usePlatformOs();
  return (
    <div className="title-tools">
      <RemoteBadge />
      {onRefresh && <IconButton icon="refresh" label={t("ui.refresh")} shortcut="F5" onClick={onRefresh} />}
      {onToggleTabs && (
        <IconButton icon={sideTabs ? "layoutTop" : "layoutSide"} label={sideTabs ? t("ui.accountsTop") : t("ui.accountsSide")} onClick={onToggleTabs} />
      )}
      {onToggleStreamer && (
        <IconButton icon={streamer ? "eyeOff" : "eye"} label={streamer ? t("ui.streamerOff") : t("ui.streamerOn")} onClick={onToggleStreamer} />
      )}
      {onToggleTheme && (
        <button type="button" className="wc" aria-label={dark ? t("ui.lightTheme") : t("ui.darkTheme")} data-tip={dark ? t("ui.lightTheme") : t("ui.darkTheme")} onClick={onToggleTheme}>
          <IconSwap name={dark ? "sun" : "moon"} />
        </button>
      )}
      {onLock ? (
        <IconButton icon="lock" label={t("ui.lockVault")} shortcut="Ctrl+L" onClick={onLock} />
      ) : (
        vaultMode === "dpapi" && (
          <span className="vault-glyph" role="img" aria-label={t(os === "macos" ? "app.vaultUnlockedKeychain" : os === "linux" ? "app.vaultUnlockedLinux" : "app.vaultUnlockedDpapi")} data-tip={t("app.encrypted")}>
            <Icon name="shield" />
          </span>
        )
      )}
    </div>
  );
}
