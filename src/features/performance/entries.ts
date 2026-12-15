import type { Entry } from "../settings/registry";
import { RANGES } from "../../ui/ranges";

const perf = { view: "settings", area: "performance" } as const;
const flags: Pick<Entry, "place" | "parent" | "when"> = { place: perf, parent: "lighterRendering", when: (c) => c.s.lighterRendering };
const mb = { unit: { text: "MB" }, short: { text: "MB" } } as const;

export const PERFORMANCE_ENTRIES: readonly Entry[] = [
  { id: "presets", place: perf, label: "performance.presets", control: { kind: "action" } },
  { id: "maxAlts", place: perf, label: "performance.preset.maxAlts", hint: "performance.tagMaxAlts", control: { kind: "action" } },
  { id: "balanced", place: perf, label: "performance.preset.balanced", hint: "performance.tagBalanced", control: { kind: "action" } },
  { id: "defaults", place: perf, label: "performance.preset.defaults", hint: "performance.tagDefaults", control: { kind: "action" } },
  { id: "bench", place: perf, label: "performance.bench.title", hint: "performance.bench.intro", control: { kind: "action" }, aliases: ["benchmark", "measure"] },
  { id: "capacity", place: perf, label: "performance.capacity.title", hint: "performance.capacity.intro", control: { kind: "action" }, aliases: ["benchmark", "capacity", "how many alts", "settings code"] },
  {
    id: "osChecks", place: perf, label: "performance.os.title",
    hint: (c) => (c.caps.os === "macos" ? "performance.os.introMac" : c.caps.os === "linux" ? "performance.os.introLinux" : "performance.os.intro"),
    control: { kind: "action" }, aliases: ["pagefile", "page file", "virtual memory", "power plan", "low power mode", "game bar", "commit", "macos", "linux"],
  },

  { id: "fpsCap", place: perf, label: "settings.fpsCap", hint: "performance.hintFps", more: "settings.fpsCapHint", field: "fpsCap", control: { kind: "offOrValue", ...RANGES.fpsCap, unit: { text: "FPS" }, short: { text: "FPS" } }, aliases: ["fps", "frame"] },
  { id: "lowGraphics", place: perf, label: "settings.lowGraphics", hint: "performance.hintLow", more: "settings.lowGraphicsHint", field: "lowGraphics", control: { kind: "switch" }, aliases: ["quality", "gpu"] },
  { id: "lighterRendering", place: perf, label: "settings.lighterRendering", hint: "performance.hintLight", more: "performance.graphicsHint", field: "lighterRendering", control: { kind: "switch" }, aliases: ["fastflags", "flags"] },
  {
    id: "msaa", ...flags, label: "performance.msaa", hint: "performance.hintMsaa", field: "renderFlags.msaa", aliases: ["antialiasing"],
    control: { kind: "select", options: [{ value: "default", label: "performance.robloxDefault" }, { value: "x1", label: { text: "x1" } }, { value: "x2", label: { text: "x2" } }, { value: "x4", label: { text: "x4" } }] },
  },
  {
    id: "texture", ...flags, label: "performance.texture", hint: "performance.hintTexture", field: "renderFlags.texture",
    control: {
      kind: "select",
      options: [
        { value: "default", label: "performance.robloxDefault" },
        { value: "lowest", label: "performance.texLowest" },
        { value: "low", label: "performance.texLow" },
        { value: "medium", label: "performance.texMedium" },
        { value: "high", label: "performance.texHigh" },
      ],
    },
  },
  {
    id: "renderMode", place: perf, parent: "lighterRendering", when: (c) => c.s.lighterRendering && c.caps.os === "windows", label: "performance.renderMode", hint: "performance.hintRenderMode", field: "renderFlags.mode", aliases: ["d3d11", "vulkan", "opengl", "directx"],
    control: {
      kind: "select",
      options: [
        { value: "default", label: "performance.robloxDefault" },
        { value: "d3d11", label: { text: "Direct3D 11" } },
        { value: "vulkan", label: { text: "Vulkan" } },
        { value: "opengl", label: { text: "OpenGL" } },
      ],
    },
  },
  { id: "graySky", ...flags, label: "performance.graySky", hint: "performance.hintGraySky", field: "renderFlags.graySky", control: { kind: "switch" }, aliases: ["skybox"] },
  { id: "noGrass", ...flags, label: "performance.noGrass", hint: "performance.hintNoGrass", field: "renderFlags.noGrass", control: { kind: "switch" } },
  { id: "lowestFrm", ...flags, label: "performance.lowestFrm", hint: "performance.hintLowestFrm", field: "renderFlags.lowestFrm", control: { kind: "switch" }, aliases: ["frm"] },
  { id: "pauseVoxelizer", ...flags, label: "performance.pauseVoxelizer", hint: "performance.hintPauseVoxelizer", field: "renderFlags.pauseVoxelizer", control: { kind: "switch" }, aliases: ["voxel"] },
  { id: "customFlags", place: perf, label: "flags.title", hint: (c) => (c.s.customFlagsScope === "account" ? "flags.hintAccount" : "flags.hint"), more: "flags.more", field: ["customFlags", "customFlagsScope"], control: { kind: "custom" }, aliases: ["fflags", "fastflags", "flags", "ClientAppSettings", "bloxstrap"], risk: "customFlags" },
  {
    id: "gpu", place: perf, when: (c) => c.gpus, label: "settings.gpu", hint: "performance.gpuShort", more: "settings.gpuHint", field: "gpu", aliases: ["graphics card", "gpu", "igpu", "dgpu", "nvidia", "radeon", "intel", "laptop", "battery"],
    control: { kind: "segmented", options: [{ value: "auto", label: "performance.gpuAuto" }, { value: "powerSaving", label: "performance.gpuPowerSaving" }, { value: "highPerformance", label: "performance.gpuHighPerformance" }] },
  },
  { id: "minimize", place: perf, label: "settings.minimize", hint: "performance.hintMinimize", more: "settings.minimizeHint", field: "minimizeOnLaunch", control: { kind: "switch" }, aliases: ["hide"] },
  { id: "tinyOnLaunch", place: perf, label: "performance.tinyOnLaunch", hint: "performance.hintTinyOnLaunch", field: "tinyOnLaunch", control: { kind: "switch" }, aliases: ["micro", "small", "tiny window size", "width", "height"] },
  { id: "mute", place: perf, when: (c) => c.caps.perClientMute, label: "performance.muteOnLaunch", hint: "performance.hintMuteOnLaunch", field: "muteOnLaunch", control: { kind: "switch" }, aliases: ["sound", "audio"] },

  { id: "adaptive", place: perf, label: "settings.adaptive", hint: "performance.adaptiveShort", more: "settings.adaptiveHint", field: "adaptive.enabled", control: { kind: "switch" }, aliases: ["background"] },
  {
    id: "adaptiveBg", place: perf, parent: "adaptive", when: (c) => c.s.adaptive.enabled, label: "settings.inBackground", more: "settings.adaptiveBgHint",
    field: ["adaptive.background.cpuCap", "adaptive.background.eco", "adaptive.background.trimEveryMin"], control: { kind: "custom" }, aliases: ["eco", "efficiency", "cpu"],
  },
  { id: "fairCap", place: perf, when: (c) => c.caps.cpuHardCap, label: "settings.fairCap", hint: "performance.fairCapShort", more: "settings.fairCapHint", field: "fairCap", control: { kind: "switch" }, aliases: ["cpu"] },
  { id: "loadShield", place: perf, when: (c) => c.caps.cpuHardCap, label: "settings.loadShield", hint: "performance.loadShieldShort", more: "settings.loadShieldHint", field: "loadShield", control: { kind: "switch" }, aliases: ["loading", "join", "boost"] },
  { id: "frameTiming", place: perf, when: (c) => c.caps.frameTiming, label: "settings.frameTiming", hint: "performance.frameTimingShort", more: "settings.frameTimingHint", field: "frameTiming", control: { kind: "switch" }, aliases: ["fps", "frame rate", "1% low", "stutter", "presentmon"] },
  {
    id: "tuner", place: perf, label: "settings.tuner", hint: "performance.tunerShort", more: "settings.tunerHint", field: "tuner.mode",
    control: { kind: "segmented", options: [{ value: "off", label: "common.off" }, { value: "watch", label: "settings.tunerWatch" }, { value: "auto", label: "settings.tunerAuto" }] },
    aliases: ["main", "main first", "stutter", "1% low", "smooth", "room", "priority", "boost"],
  },
  {
    id: "tunerAim", place: perf, parent: "tuner", when: (c) => c.s.tuner.mode !== "off", label: "settings.tunerAim", more: "settings.tunerAimHint", field: "tuner.aim",
    control: { kind: "segmented", options: [{ value: "strict", label: "settings.tunerStrict" }, { value: "balanced", label: "settings.tunerBalanced" }, { value: "relaxed", label: "settings.tunerRelaxed" }] },
  },
  {
    id: "tunerPicks", place: perf, parent: "tuner", when: (c) => c.s.tuner.mode !== "off", label: "settings.tunerPicks", hint: "settings.tunerPicksHint", control: { kind: "custom" },
    aliases: ["pick", "suggestion", "new alts", "fps cap", "graphics card"],
  },
  {
    id: "tunerForget", place: perf, parent: "tuner", when: (c) => c.s.tuner.mode !== "off", label: "settings.tunerForget", hint: "settings.tunerForgetHint", control: { kind: "action" },
    aliases: ["forget", "reset", "relearn", "start over"],
  },
  { id: "spread", place: perf, when: (c) => c.caps.coreAffinity, label: "settings.spread", more: "settings.spreadHint", field: "autoSpread", control: { kind: "switch" }, aliases: ["affinity", "cores"] },
  {
    id: "trim", place: perf, when: (c) => c.caps.memoryTrim, label: "settings.trim", hint: "performance.trimShort", more: ["settings.trimHint", "settings.commitStays"], field: "trimEveryMin",
    control: { kind: "offOrValue", ...RANGES.trimMin, unit: "settings.unit.minutes", short: "settings.unit.min" }, aliases: ["ram", "working set"],
  },
  {
    id: "memThrottle", place: perf, when: (c) => c.caps.cpuHardCap, label: "settings.memThrottle", hint: "performance.memThrottleShort", more: ["settings.memThrottleHint", "settings.noMemoryFreed"], field: "memThrottle.mb",
    control: { kind: "offOrValue", ...RANGES.memThrottleMb, ...mb }, aliases: ["ram", "commit"],
  },
  {
    id: "memThrottleCpu", place: perf, parent: "memThrottle", when: (c) => c.caps.cpuHardCap && c.s.memThrottle.mb > 0, label: "settings.memThrottleCpu", field: "memThrottle.cpuCap",
    control: { kind: "segmented", mono: true, options: [25, 10, 5, 2].map((n) => ({ value: n, label: { key: "settings.percent", params: { n } } })) },
  },
  {
    id: "memRestart", place: perf, label: "settings.memRestart", hint: "performance.memRestartShort", more: "settings.memRestartHint", field: "memRestartMb",
    control: { kind: "offOrValue", ...RANGES.memRestartMb, ...mb }, aliases: ["ram", "commit", "relaunch"],
  },
  {
    id: "memPressureClose", place: perf, label: "settings.memPressureClose", hint: "performance.memPressureCloseShort", more: "settings.memPressureCloseHint", field: "memPressureClosePct",
    control: { kind: "offOrValue", ...RANGES.memPressurePct, unit: "settings.unit.percent", short: "settings.unit.pct" }, aliases: ["ram", "memory", "close", "newest", "rule"],
  },

  { id: "previewFps", place: perf, label: "dashboard.previewFps", hint: "performance.previewFpsHint", more: "performance.previewFpsMore", field: "local:previewFps", control: { kind: "custom" }, aliases: ["fps", "preview"] },

  { id: "bandwidth", place: perf, when: (c) => c.caps.bandwidthLimit, label: "settings.bandwidth", more: "settings.bandwidthHint", field: "bandwidthKbps", control: { kind: "custom" }, aliases: ["qos", "upload", "kbps", "network"], risk: "bandwidth" },

  { id: "share", place: perf, label: "performance.shareTitle", hint: "performance.shareHint", control: { kind: "action" }, aliases: ["export", "import", "code", "profile"] },
  { id: "gameRules", place: perf, label: "performance.gameRules", hint: "performance.gameRulesHint", control: { kind: "action" }, aliases: ["game", "per game", "place"] },
];
