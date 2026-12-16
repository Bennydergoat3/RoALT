import { useEffect, useRef, useState } from "react";
import { defaultRelayUrl, detectDeviceLabel, isOfficialDashboard, type PairedPc } from "../storage";
import { pairWithManualCode, pairWithQr, type PairOffer } from "../transport";
import { nameKey } from "../validate";

const DOWNLOAD_URL = "https://github.com/inspectsoftware/RoALT/releases/latest";

const pill =
  "inline-flex h-12 items-center justify-center gap-2.5 rounded-full px-[22px] text-[17px] font-medium whitespace-nowrap transition-[background-color,scale] duration-200 active:scale-[.97] disabled:opacity-40 disabled:active:scale-100";
const inkPill = `${pill} bg-[#111] text-[#f2f2ef] hover:bg-[#2a2a2a] disabled:hover:bg-[#111]`;
const fieldPill = `${pill} bg-[#e6e6e1] text-[#111] hover:bg-[#dcdcd6]`;
const panel = "rounded-2xl bg-[#e6e6e1] p-5 text-center";
const warning = "rounded-xl bg-[#f6e7b8] px-3.5 py-2.5 text-[13px] text-[#5c4300]";
const failure = "rounded-xl bg-[#f7d9d4] px-3.5 py-2.5 text-[13px] text-[#8a1f11]";
const input = "w-full rounded-xl bg-[#e6e6e1] text-[#111] outline-none placeholder:text-[#9a9a92] focus-visible:ring-2 focus-visible:ring-[#111]";

export function PairView({
  qrHash,
  pairedPcs,
  onPaired,
  onCancel,
  canCancel,
}: {
  qrHash: { pairId: string; secretB64: string } | null;
  pairedPcs: PairedPc[];
  onPaired: (pc: PairedPc) => Promise<void>;
  onCancel?: () => void;
  canCancel: boolean;
}) {
  const [code, setCode] = useState("");
  const [label, setLabel] = useState(() => detectDeviceLabel());
  const [relayUrl, setRelayUrl] = useState(() => defaultRelayUrl());
  const [showRelay, setShowRelay] = useState(false);
  const [sas, setSas] = useState<string | null>(null);
  const [offer, setOffer] = useState<PairOffer | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const cancelRef = useRef<(() => void) | null>(null);
  const lookalike = offer && pairedPcs.find((p) => p.pcId !== offer.pc.pcId && nameKey(p.pcName) === nameKey(offer.pc.pcName));

  const accept = async (o: PairOffer) => {
    setConfirming(true);
    setError(null);
    try {
      await onPaired(await o.confirm());
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
      setOffer(null);
      setSas(null);
    } finally {
      setConfirming(false);
    }
  };

  useEffect(() => {
    if (!qrHash) return;
    let active = true;
    setBusy(true);
    setError(null);
    setOffer(null);
    const task = pairWithQr(relayUrl, qrHash.pairId, qrHash.secretB64, label);
    cancelRef.current = task.cancel;
    task.promise
      .then((o) => {
        if (active) setOffer(o);
      })
      .catch((e: unknown) => {
        const msg = e instanceof Error ? e.message : String(e);
        if (active && msg !== "Cancelled") setError(msg);
      })
      .finally(() => {
        if (active) setBusy(false);
      });
    return () => {
      active = false;
      task.cancel();
    };
  }, [qrHash]);

  const submitManual = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleaned = code.trim().toUpperCase();
    if (cleaned.length < 6) return;
    setBusy(true);
    setError(null);
    setSas(null);
    const task = pairWithManualCode(relayUrl, cleaned, label.trim() || detectDeviceLabel(), (digits) => {
      setSas(digits);
    });
    cancelRef.current = task.cancel;
    try {
      setOffer(await task.promise);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg !== "Cancelled") setError(msg);
      setSas(null);
    } finally {
      setBusy(false);
    }
  };

  const cancelOffer = () => {
    cancelRef.current?.();
    cancelRef.current = null;
    setOffer(null);
    setSas(null);
    if (qrHash) onCancel?.();
  };

  return (
    <div className="pair-view flex min-h-screen flex-col bg-[#f2f2ef] font-[Geist,'Segoe_UI',system-ui,sans-serif] text-[#111] antialiased [color-scheme:light] selection:bg-[#111] selection:text-[#f2f2ef]">
      <header className="flex h-16 items-center justify-center text-[13px]">
        <div className="flex flex-col items-center text-center leading-[1.15]">
          <b className="font-semibold">RoALT</b>
          <span>Remote</span>
        </div>
      </header>

      <main className="mx-auto w-full max-w-md flex-1 px-4 pt-[clamp(20px,5vh,56px)] pb-10">
        <h1 className="text-center text-[clamp(34px,9vw,44px)] leading-[1.02] font-semibold tracking-[-.035em] text-balance">Pair a RoALT PC</h1>
        <p className="mt-2 text-center text-[15px] text-[#55554f]">End-to-end encrypted · No account required</p>

        <div className="mt-8">
          {offer ? (
            <div className={panel}>
              <div className="text-[13px] text-[#55554f]">{offer.sas ? "Compare with your PC" : "Approved on the PC"}</div>
              <div className="my-3 text-2xl font-semibold tracking-[-.02em] break-words">
                Pair with <bdi>{offer.pc.pcName}</bdi>?
              </div>
              {lookalike && (
                <div role="alert" className={`mb-3 text-left ${warning}`}>
                  This is not your paired PC <bdi>{lookalike.pcName}</bdi>, only a PC with a name that looks the same. Pair only if you
                  expected a second PC with this name.
                </div>
              )}
              {offer.sas ? (
                <>
                  <div className="my-2 font-mono text-3xl font-bold tracking-[0.2em]">{offer.sas}</div>
                  <p className="text-[13px] text-[#55554f]">
                    Pair only if RoALT on your PC shows exactly this code. If the codes differ, or RoALT shows no code, cancel: someone
                    else answered.
                  </p>
                </>
              ) : (
                <p className="text-[13px] text-[#55554f]">Continue only if you opened this QR code on your own PC.</p>
              )}
              {error && <div className={`mt-3 text-left ${failure}`}>{error}</div>}
              <div className="mt-5 flex justify-center gap-2">
                <button type="button" onClick={cancelOffer} className={`${pill} bg-[#f2f2ef] hover:bg-[#dcdcd6]`}>
                  Cancel
                </button>
                <button type="button" disabled={confirming} onClick={() => void accept(offer)} className={inkPill}>
                  {confirming ? "Pairing…" : offer.sas ? "Codes match, pair" : "Pair"}
                </button>
              </div>
            </div>
          ) : sas ? (
            <div className={panel}>
              <div className="text-[13px] text-[#55554f]">Verify on your PC</div>
              <div className="my-3 font-mono text-4xl font-bold tracking-[0.2em]">{sas}</div>
              <p className="text-[13px] text-[#55554f]">
                Check that this 6-digit code matches the dialog in RoALT on your PC, then click <strong className="text-[#111]">Approve</strong>{" "}
                there. You confirm here next.
              </p>
              <button type="button" onClick={cancelOffer} className={`mt-5 ${pill} bg-[#f2f2ef] hover:bg-[#dcdcd6]`}>
                Cancel
              </button>
            </div>
          ) : qrHash && busy ? (
            <div className={panel}>
              <div className="mx-auto mb-3 h-7 w-7 animate-spin rounded-full border-2 border-[#111] border-t-transparent" />
              <div className="text-[17px] font-medium">Waiting for approval on your PC…</div>
              <p className="mt-1 text-[13px] text-[#55554f]">Click Approve in RoALT on the PC that shows the QR code.</p>
              <p className={`mt-3 text-left ${warning}`}>
                RoALT should say this request <strong>scanned the QR code</strong>, with no 6-digit code. If it shows a 6-digit code or says
                the code was typed, click Deny there: someone else answered.
              </p>
              <button type="button" onClick={cancelOffer} className={`mt-5 ${pill} bg-[#f2f2ef] hover:bg-[#dcdcd6]`}>
                Cancel
              </button>
            </div>
          ) : (
            <form onSubmit={(e) => void submitManual(e)} className="space-y-5">
              <p className="text-[15px] leading-normal text-[#55554f]">
                Open <strong className="font-semibold text-[#111]">RoALT → Settings → Remote → Pair device</strong> on your Windows PC, then
                scan the QR code or enter the 8-character code below:
              </p>

              <div>
                <label htmlFor="pair-code" className="mb-1.5 block text-[13px] font-medium text-[#55554f]">
                  Pairing code
                </label>
                <input
                  id="pair-code"
                  type="text"
                  value={code}
                  onChange={(e) => setCode(e.target.value.toUpperCase())}
                  placeholder="ABCD-1234"
                  autoComplete="off"
                  className={`${input} px-4 py-3.5 text-center font-mono text-xl font-semibold tracking-[0.18em]`}
                />
              </div>

              <div>
                <label htmlFor="pair-label" className="mb-1.5 block text-[13px] font-medium text-[#55554f]">
                  This device's name
                </label>
                <input
                  id="pair-label"
                  type="text"
                  value={label}
                  onChange={(e) => setLabel(e.target.value)}
                  maxLength={64}
                  className={`${input} px-4 py-3 text-[15px]`}
                />
              </div>

              {!isOfficialDashboard() && (
                <div>
                  <button type="button" onClick={() => setShowRelay((v) => !v)} className="text-[13px] text-[#55554f] hover:text-[#111]">
                    {showRelay ? "Hide relay URL" : "Custom relay URL…"}
                  </button>
                  {showRelay && (
                    <input
                      type="text"
                      value={relayUrl}
                      onChange={(e) => setRelayUrl(e.target.value)}
                      className={`${input} mt-2 px-3 py-2 font-mono text-xs`}
                    />
                  )}
                </div>
              )}

              {error && <div className={failure}>{error}</div>}

              <div className="flex items-center gap-2 pt-1">
                {canCancel && onCancel && (
                  <button type="button" onClick={onCancel} className={fieldPill}>
                    Back
                  </button>
                )}
                <button type="submit" disabled={busy || code.trim().length < 6} className={`flex-1 ${inkPill}`}>
                  {busy ? "Connecting…" : "Pair device"}
                </button>
              </div>
            </form>
          )}
        </div>

        {pairedPcs.length === 0 && (
          <div className="mt-8 flex flex-col items-center gap-3 border-t border-[rgb(17_17_17/.12)] pt-8 text-center">
            <p className="text-[15px] text-[#55554f]">Don't have RoALT on your PC yet?</p>
            <a href={DOWNLOAD_URL} target="_blank" rel="noopener noreferrer" className={`w-full ${fieldPill}`}>
              <svg viewBox="0 0 16 16" className="h-4 w-4 flex-none" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M8 2.5v8M4.8 7.3 8 10.5l3.2-3.2M2.5 13.5h11" />
              </svg>
              Download RoALT
            </a>
          </div>
        )}

        <p className="mt-10 text-[12px] leading-relaxed text-[#55554f]">
          Pairing keys stay in this browser, and commands and previews are end-to-end encrypted. The relay still sees which PCs this browser
          connects to and when, and the server that hosts this page could change its code. Cookies and vault passwords never leave your PC.
        </p>
      </main>
    </div>
  );
}
