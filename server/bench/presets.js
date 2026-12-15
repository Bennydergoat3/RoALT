const PARKED = { fpsCap: 10, lowGraphics: true, minimizeOnLaunch: true, muteOnLaunch: true };

export const PRESETS = {
  P: {
    settings: PARKED,
    targets: { heartbeatRate: 9, heartbeatGapP99Ms: 250, etwAvgFps: 9 },
  },
  W: {
    settings: { fpsCap: 15, lowGraphics: true, tinyOnLaunch: true, microWidth: 240, microHeight: 180, muteOnLaunch: true },
    targets: { avgFps: 13.5, lowFps: 7.5 },
  },
  A: {
    settings: { fpsCap: 30, lowGraphics: true, muteOnLaunch: true },
    targets: { avgFps: 27, lowFps: 20 },
  },
  M: {
    settings: PARKED,
    targets: { mainAvgFps: 54, mainLowFps: 40, alts: "P" },
  },
};

export const LIMITS = ["Frames", "Ram", "Cpu", "Gpu", "Join", "Accounts"];

function b64url(text) {
  return btoa(String.fromCharCode(...new TextEncoder().encode(text))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function settingsCode(preset) {
  return `LAB1-${b64url(JSON.stringify(PRESETS[preset].settings))}`;
}
