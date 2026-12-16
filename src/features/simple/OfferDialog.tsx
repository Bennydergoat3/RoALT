import { t } from "../../i18n";
import { VIEW_NAME, type Request } from "../../app/navigation";
import { Button } from "../../ui/Button";
import { Dialog } from "../../ui/Dialog";
import { ReviewProvider } from "../performance/panels";
import { AREAS } from "../settings/areas";
import { EntryRow, Renderers } from "../settings/kit/SettingRow";
import { entry } from "../settings/registry";
import { RENDERERS } from "../settings/SettingsView";

const nameOf = (r: Request) => {
  if (r.setting) return t(entry(r.setting).label);
  const area = r.view === "settings" && AREAS.find((a) => a.id === r.area);
  return t(area ? area.label : VIEW_NAME[r.view]);
};

export default function OfferDialog({ request: r, open, onClose, onAdvanced }: { request: Request; open: boolean; onClose: () => void; onAdvanced: () => void }) {
  const row = r.setting && entry(r.setting).place.view === "settings" ? entry(r.setting) : null;
  return (
    <Dialog open={open} onClose={onClose} title={nameOf(r)} width={560}>
      <div className="dlg-body">
        {row ? (
          <Renderers value={RENDERERS}>
            <ReviewProvider><EntryRow id={row.id} /></ReviewProvider>
          </Renderers>
        ) : (
          <p className="text-fg-2">{t("simple.offer", { name: nameOf(r) })}</p>
        )}
      </div>
      <div className="dlg-foot">
        <Button variant={row ? "ghost" : "primary"} onClick={onAdvanced}>{t(row ? "simple.offerMore" : "simple.turnOn")}</Button>
        <Button variant={row ? "primary" : "secondary"} onClick={onClose}>{t(row ? "common.done" : "common.cancel")}</Button>
      </div>
    </Dialog>
  );
}
