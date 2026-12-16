import assert from "node:assert/strict";
import { basicsOf, clearPatch, firstMissing, fpsPatch, friendHidden, friendRows, isPrivateLink, joinFrom, joinTarget, launchable, searchable } from "../src/features/simple/rules.ts";

const acct = (over) => ({ id: 1, status: "valid", standing: "good", ...over });
assert.equal(launchable(acct({}), new Set()), "ok");
assert.equal(launchable(acct({}), new Set([1])), "playing");
assert.equal(launchable(acct({ standing: "banned" }), new Set()), "banned");
assert.equal(launchable(acct({ status: "unknown" }), new Set()), "check");
assert.equal(launchable(acct({ status: "expired" }), new Set()), "signIn");

const friend = (userId, over, accountId = null) => ({ userId, accountId, displayName: `f${userId}`, presence: { kind: "inGame", placeId: 11, rootPlaceId: 10, gameId: "job", ...over } });
const here = friend(1, {});
const elsewhere = friend(2, { placeId: 20, rootPlaceId: 20 });
const hidden = friend(3, { gameId: null });
const offline = friend(4, { kind: "offline" });
const chosenOwn = friend(5, {}, 7);
assert.deepEqual(friendRows([elsewhere, here, offline, chosenOwn], 10, [7]).map((c) => c.userId), [1, 2]);
assert.equal(friendHidden(hidden), true);
assert.deepEqual(joinTarget(10, { kind: "friend", friend: here }), { kind: "server", placeId: 11, jobId: "job" });
assert.deepEqual(joinTarget(10, { kind: "friend", friend: hidden }), { kind: "followUser", userId: 3 });
assert.equal(joinTarget(10, { kind: "friend", friend: null }), null);
assert.equal(joinTarget(undefined, { kind: "public" }), null);
assert.equal(joinTarget(10, { kind: "private", server: { accessCode: null }, link: null }), null);

const place = { kind: "place", placeId: 10, launchData: null };
const server = { kind: "server", placeId: 10, jobId: "job" };
const share = { kind: "shareLink", code: "c", linkType: "PrivateServer" };
assert.equal(joinFrom(place).join.kind, "public");
assert.equal(joinFrom({ ...place, launchData: "x" }).join.kind, "link");
assert.deepEqual(joinFrom(server), { placeId: 10, join: { kind: "link", target: server } });
assert.equal(joinFrom(share).join.kind, "private");
assert.equal(isPrivateLink(share), true);
assert.equal(isPrivateLink(place), false);
assert.equal(firstMissing(0, 10, { kind: "public" }), 0);
assert.equal(firstMissing(1, undefined, { kind: "public" }), 1);
assert.equal(firstMissing(1, undefined, joinFrom(share).join), 2);
assert.equal(firstMissing(2, 10, { kind: "public" }), 2);

assert.equal(searchable("a"), false);
assert.equal(searchable("pet"), true);
assert.equal(searchable("x".repeat(51)), false);
assert.equal(searchable("https://www.roblox.com/games/920587237"), false);

const own = { profile: { muteOnLaunch: true, fpsCap: 0 } };
assert.deepEqual(fpsPatch(own, 0), { fpsCap: 0, profile: { muteOnLaunch: true, fpsCap: 0 } });
assert.equal(fpsPatch(own, 30).profile.fpsCap, undefined);
assert.deepEqual(JSON.parse(JSON.stringify(clearPatch(own, "fpsCap"))), { fpsCap: 0, profile: { muteOnLaunch: true } });
assert.deepEqual(JSON.parse(JSON.stringify(clearPatch(own, "mute"))), { profile: { fpsCap: 0 } });

const settings = { lowGraphics: true, fpsCap: 30, muteOnLaunch: false, autoRejoin: true, autoRestartOnCrash: false, antiAfk: { enabled: true } };
const plain = { fullQuality: false, allowDisconnect: false, fpsCap: null, profile: null, clientLimits: null };
const basics = (over, run = {}) => basicsOf(settings, { ...plain, ...over }, { ...plain, ...over, ...run });
assert.deepEqual(basics({}), { lowGraphics: true, graphicsLocked: false, fpsCap: 30, mute: false, rejoin: true, rejoinLocked: false, idle: true });
assert.equal(basics({ fullQuality: true }).lowGraphics, false);
assert.equal(basics({}, { fullQuality: true }).graphicsLocked, true);
assert.equal(basics({}, { allowDisconnect: true }).rejoinLocked, true);
assert.equal(basics({}, { fpsCap: 15 }).fpsCap, 15);
assert.equal(basics({ profile: { fpsCap: 0 } }, { fpsCap: 15 }).fpsCap, 0);
assert.equal(basics({ clientLimits: { antiAfk: false } }).idle, false);

console.log("simple mode rules OK");
