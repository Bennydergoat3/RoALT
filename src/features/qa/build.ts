export const QA_BUILD = import.meta.env.VITE_ROALT_QA === "1" || (import.meta.env.DEV && new URLSearchParams(location.search).has("qaBuild"));
export const QA_DISCORD = "https://discord.com/channels/1558550454336495646/1566401945416241202";
