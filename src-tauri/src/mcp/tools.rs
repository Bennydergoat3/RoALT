use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use super::Session;
use crate::App;
use crate::model::{AccountStatus, ActivityKind, McpAccess, ParsedInput, RemoteRole};
use crate::remote::dispatch;
use crate::remote::protocol::{RemoteCommand, RemoteEvent};

const MAX_ACTIVITY: usize = 200;
const ACTIVITY_DAYS: i64 = 14;
pub(super) const HELD: &str = "The user took control of this client (Take control). Leave it alone.";
const HELD_ACCOUNT: &str = "The user took control of a client on that account (Take control). Launching it again would kick them out. Leave that account alone.";
const HELD_SOME: &str = "The user took control of some clients (Take control). Close the others one by one instead.";
pub(super) const LOCKED: &str =
    "Roblox locked this account or wants a human check. Only the user can fix it, by opening the account on roblox.com from RoALT (Unlock). Don't retry it.";

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

fn tool(name: &str, title: &str, description: &str, input: Value, read_only: bool, destructive: bool) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": { "readOnlyHint": read_only, "destructiveHint": destructive, "openWorldHint": false },
    })
}

fn all() -> Vec<(McpAccess, Value)> {
    let id = json!({ "type": "string", "description": "A running client's instance id, from `status`." });
    let account = json!({ "type": "integer", "description": "An account id, from `status`." });
    let target = json!({ "type": "string", "description": "Where to go: a Roblox game or server link, private server or share link, roblox:// or roalt:// link, or a place id." });
    let fps = json!({ "type": "integer", "minimum": 0, "description": "Optional frame cap for the client. 0 means none." });
    let unit = |what: &str| json!({ "type": "number", "minimum": -1, "maximum": 1, "description": what });
    use McpAccess::{Manage, Play, Read};
    vec![
        (Read, tool("status", "RoALT status", "Everything RoALT knows right now: accounts (id, name, status, standing), running clients (instance id, account, game, state, notes, held), favourites, groups, live metrics, PC usage, a running batch and recent crashes. Call this first.", obj(json!({}), &[]), true, false)),
        (Read, tool("recent_activity", "Recent activity", "Recent events, newest first: launches, drops, crashes, relaunches, sign-in trouble, unlocks and AI agent actions.", obj(json!({
            "limit": { "type": "integer", "minimum": 1, "maximum": MAX_ACTIVITY, "description": "How many events. Default 50." },
            "accountId": account,
        }), &[]), true, false)),
        (Manage, tool("launch", "Launch an account", "Starts a Roblox client for one account and joins the target.", obj(json!({ "accountId": account, "target": target, "fpsCap": fps }), &["accountId", "target"]), false, false)),
        (Manage, tool("bulk_launch", "Launch several accounts", "Starts clients for several accounts one after another, with RoALT's launch delay. Returns a batch id.", obj(json!({
            "accountIds": { "type": "array", "items": { "type": "integer" }, "minItems": 1 },
            "target": target,
            "sameServer": { "type": "string", "enum": ["off", "pickFirst", "followFirst", "ownPrivate", "randomPublic", "closest", "mostFull"], "description": "How to keep them together. Default off." },
            "fpsCap": fps,
        }), &["accountIds", "target"]), false, false)),
        (Manage, tool("launch_favourite", "Launch a favourite", "Launches a saved favourite, with its own accounts unless accountIds is given.", obj(json!({
            "favouriteId": { "type": "integer" },
            "accountIds": { "type": "array", "items": { "type": "integer" } },
            "fpsCap": fps,
        }), &["favouriteId"]), false, false)),
        (Manage, tool("cancel_batch", "Cancel a batch", "Stops a running bulk launch.", obj(json!({ "batchId": { "type": "string" } }), &["batchId"]), false, false)),
        (Manage, tool("rejoin", "Rejoin", "Rejoins a client to the server it was in.", obj(json!({ "id": id }), &["id"]), false, false)),
        (Manage, tool("move_server", "Move to another server", "Moves a client to another game or server.", obj(json!({ "id": id, "target": target, "fpsCap": fps }), &["id", "target"]), false, false)),
        (Manage, tool("close", "Close a client", "Closes one Roblox client.", obj(json!({ "id": id, "force": { "type": "boolean", "description": "Kill it instead of asking it to close." } }), &["id"]), false, true)),
        (Manage, tool("close_all", "Close all clients", "Closes every Roblox client RoALT runs.", obj(json!({}), &[]), false, true)),
        (Manage, tool("set_anti_afk", "Anti-AFK", "Turns anti-AFK on or off for one client.", obj(json!({ "id": id, "enabled": { "type": "boolean" } }), &["id", "enabled"]), false, false)),
        (Manage, tool("set_limits", "Client limits", "Sets one client's CPU cap, eco mode and memory trim.", obj(json!({ "id": id, "limits": {
            "type": "object",
            "properties": {
                "cpuCap": { "type": ["integer", "null"], "minimum": 1, "maximum": 100, "description": "CPU cap in percent, or null for none." },
                "eco": { "type": "boolean" },
                "trimEveryMin": { "type": ["integer", "null"], "minimum": 1, "description": "Trim memory every N minutes, or null." },
            },
        } }), &["id", "limits"]), false, false)),
        (Manage, tool("trim_memory", "Trim memory", "Frees a client's unused memory now.", obj(json!({ "id": id }), &["id"]), false, false)),
        (Manage, tool("show_window", "Show a window", "Focuses, minimizes or restores one client's window, or every window when id is left out.", obj(json!({
            "id": id,
            "what": { "type": "string", "enum": ["focus", "minimize", "restore"] },
        }), &["what"]), false, false)),
        (Manage, tool("tile_windows", "Tile windows", "Arranges every client window in a grid.", obj(json!({ "micro": { "type": "boolean", "description": "Make them tiny." } }), &[]), false, false)),
        (Manage, tool("stop_relaunch", "Stop relaunching", "Stops RoALT from relaunching a client that dropped.", obj(json!({ "id": id }), &["id"]), false, false)),
        (Manage, tool("retry_relaunch", "Retry relaunches", "Retries every relaunch that was waiting or gave up.", obj(json!({}), &[]), false, false)),
        (Play, tool("screenshot", "See a client", "A picture of one client's window, plus its state. The client must not be minimized.", obj(json!({
            "id": id,
            "width": { "type": "integer", "minimum": 320, "maximum": 1280, "description": "Picture width in pixels. Default 960." },
        }), &["id"]), true, false)),
        (Play, tool("click", "Click", "Taps a point in the client. x and y are fractions of the window: 0,0 is top left, 1,1 bottom right.", obj(json!({
            "id": id,
            "x": { "type": "number", "minimum": 0, "maximum": 1 },
            "y": { "type": "number", "minimum": 0, "maximum": 1 },
        }), &["id", "x", "y"]), false, false)),
        (Play, tool("hold_keys", "Move", "Holds movement keys together for a while, then lets go. W forward, S back, A left, D right, Space jump.", obj(json!({
            "id": id,
            "keys": { "type": "array", "items": { "type": "string", "enum": ["W", "A", "S", "D", "Space"] }, "minItems": 1 },
            "ms": { "type": "integer", "minimum": 50, "maximum": 5000 },
        }), &["id", "keys", "ms"]), false, false)),
        (Play, tool("press_key", "Press a key", "Taps one game key once.", obj(json!({
            "id": id,
            "key": { "type": "string", "enum": super::play::KEY_NAMES },
        }), &["id", "key"]), false, false)),
        (Play, tool("look", "Turn the camera", "Drags the camera. dx and dy are fractions of the window to drag across: dx 0.25 turns right a little.", obj(json!({
            "id": id,
            "dx": unit("Sideways drag, -1 to 1."),
            "dy": unit("Up and down drag, -1 to 1."),
        }), &["id", "dx", "dy"]), false, false)),
    ]
}

pub fn listed(access: McpAccess) -> Vec<Value> {
    all().into_iter().filter(|(need, _)| access != McpAccess::Off && *need <= access).map(|(_, t)| t).collect()
}

fn need_of(name: &str) -> Option<McpAccess> {
    all().into_iter().find(|(_, t)| t["name"] == name).map(|(need, _)| need)
}

pub async fn call(app: &AppHandle, session: &Session, access: McpAccess, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let args = params.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
    match run(app, session, access, name, &args).await {
        Ok(content) => json!({ "content": content }),
        Err(why) => json!({ "content": [text(why)], "isError": true }),
    }
}

pub(super) fn text(t: impl Into<String>) -> Value {
    json!({ "type": "text", "text": t.into() })
}

fn allowed(access: McpAccess, name: &str) -> Result<(), String> {
    let need = need_of(name).ok_or_else(|| format!("There is no tool called {name}."))?;
    if access == McpAccess::Off {
        return Err("AI agent access is off. Ask the user to turn it on in RoALT Settings > Developer > AI agents.".to_owned());
    }
    if need > access {
        return Err(format!("The user allowed {access:?} access, and this tool needs {need:?}. Ask the user to raise it in RoALT Settings > Developer > AI agents."));
    }
    Ok(())
}

async fn run(app: &AppHandle, session: &Session, access: McpAccess, name: &str, args: &Map<String, Value>) -> Result<Vec<Value>, String> {
    allowed(access, name)?;
    match name {
        "status" => Ok(vec![text(status(app)?)]),
        "recent_activity" => Ok(vec![text(activity(app, args)?)]),
        n if need_of(n) == Some(McpAccess::Play) => super::play::run(app, session, n, args).await,
        n => manage(app, session, n, args).await,
    }
}

fn status(app: &AppHandle) -> Result<String, String> {
    let events = dispatch::build_snapshot(app, "this PC", RemoteRole::Readonly);
    serde_json::to_string(&events).map_err(|e| e.to_string())
}

fn activity(app: &AppHandle, args: &Map<String, Value>) -> Result<String, String> {
    let limit = args.get("limit").and_then(Value::as_u64).map_or(50, |n| (n as usize).clamp(1, MAX_ACTIVITY));
    let account = args.get("accountId").and_then(Value::as_i64);
    let since = crate::commands::now_ms() - ACTIVITY_DAYS * 86_400_000;
    let events = app.state::<App>().db.events(since).map_err(|e| e.message())?;
    let picked: Vec<_> = events.into_iter().filter(|e| account.is_none() || e.account_id == account).take(limit).collect();
    serde_json::to_string(&picked).map_err(|e| e.to_string())
}

async fn manage(app: &AppHandle, session: &Session, name: &str, args: &Map<String, Value>) -> Result<Vec<Value>, String> {
    if let Some(why) = refused(app, name, args) {
        return Err(why.to_owned());
    }
    let delay = app.state::<App>().db.settings().map(|v| v.launch_delay_ms).map_err(|e| e.message())?;
    let mut args = args.clone();
    if name == "set_limits" {
        merge_limits(app, &mut args);
    }
    let cmd = command(name, &args, delay)?;
    match dispatch::execute(app, &session.label, RemoteRole::Control, 0, cmd).await {
        RemoteEvent::RpcResult { ok: true, data, .. } => {
            done(app, session, name, &args);
            Ok(vec![text(data.map_or_else(|| "Done.".to_owned(), |d| d.to_string()))])
        }
        RemoteEvent::RpcResult { error, .. } => Err(error.unwrap_or_else(|| "RoALT couldn't do that.".to_owned())),
        _ => Err("RoALT answered unexpectedly.".to_owned()),
    }
}

fn merge_limits(app: &AppHandle, args: &mut Map<String, Value>) {
    let id = args.get("id").and_then(Value::as_str);
    let Some(inst) = app.state::<App>().tracker.list().into_iter().find(|i| Some(i.id.as_str()) == id) else { return };
    let Ok(Value::Object(mut limits)) = serde_json::to_value(inst.limits) else { return };
    if let Some(Value::Object(asked)) = args.get("limits") {
        limits.extend(asked.clone());
    }
    args.insert("limits".into(), Value::Object(limits));
}

fn done(app: &AppHandle, session: &Session, name: &str, args: &Map<String, Value>) {
    let instance = args.get("id").and_then(Value::as_str);
    let account = args.get("accountId").and_then(Value::as_i64).or_else(|| {
        let id = instance?;
        app.state::<App>().tracker.list().into_iter().find(|i| i.id == id).map(|i| i.account_id)
    });
    let detail = format!("{}: {name}", session.label);
    crate::activity::record(app, account, instance, ActivityKind::Agent, Some(&detail));
    crate::commands::notice(app, false, tr!("{agent} used {action}", agent = session.label, action = name));
}

fn refused(app: &AppHandle, name: &str, args: &Map<String, Value>) -> Option<&'static str> {
    let s = app.state::<App>();
    let locked = |id: i64| s.db.account(id).is_ok_and(|a| a.status == AccountStatus::Challenged);
    let clients = s.tracker.list();
    let all_windows = name == "close_all" || (name == "show_window" && !args.contains_key("id"));
    if all_windows && clients.iter().any(|i| i.held) {
        return Some(HELD_SOME);
    }
    if let Some(id) = args.get("id").and_then(Value::as_str)
        && let Some(inst) = clients.iter().find(|i| i.id == id)
    {
        if inst.held {
            return Some(HELD);
        }
        if matches!(name, "rejoin" | "move_server") && locked(inst.account_id) {
            return Some(LOCKED);
        }
    }
    let accounts = launched_accounts(&s, name, args);
    if accounts.iter().any(|a| clients.iter().any(|i| i.held && i.account_id == *a)) {
        return Some(HELD_ACCOUNT);
    }
    accounts.into_iter().any(locked).then_some(LOCKED)
}

fn launched_accounts(s: &App, name: &str, args: &Map<String, Value>) -> Vec<i64> {
    let one = args.get("accountId").and_then(Value::as_i64);
    let mut ids: Vec<i64> = one.into_iter().chain(args.get("accountIds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64)).collect();
    if name == "launch_favourite"
        && ids.is_empty()
        && let Some(fav) = args.get("favouriteId").and_then(Value::as_i64)
        && let Some(row) = s.db.favourites().ok().and_then(|rows| rows.into_iter().find(|f| f.id == fav))
    {
        ids = crate::commands::favourite_of(s, row).and_then(|f| crate::commands::favourite_accounts(s, &f)).unwrap_or_default();
    }
    ids
}

fn command(name: &str, args: &Map<String, Value>, delay_ms: u32) -> Result<RemoteCommand, String> {
    let mut a = args.clone();
    let op = match name {
        "launch" => {
            parse_target(&mut a)?;
            "launch"
        }
        "bulk_launch" => {
            parse_target(&mut a)?;
            let request = json!({
                "accountIds": a.remove("accountIds"),
                "target": a.remove("target"),
                "delayMs": delay_ms,
                "sameServer": a.remove("sameServer").unwrap_or_else(|| json!("off")),
                "fpsCap": a.remove("fpsCap"),
            });
            a.insert("request".into(), request);
            "bulkLaunch"
        }
        "launch_favourite" => "launchFavourite",
        "cancel_batch" => "bulkCancel",
        "rejoin" => "instanceRejoin",
        "move_server" => {
            parse_target(&mut a)?;
            "instanceMove"
        }
        "close" => {
            a.entry("force").or_insert(json!(false));
            "instanceClose"
        }
        "close_all" => "instancesCloseAll",
        "set_anti_afk" => "instanceSetAntiAfk",
        "set_limits" => "instanceSetLimits",
        "trim_memory" => "instanceTrim",
        "show_window" if a.contains_key("id") => "instanceShow",
        "show_window" => "instancesShowAll",
        "tile_windows" => {
            a.entry("micro").or_insert(json!(false));
            "instancesTile"
        }
        "stop_relaunch" => "instanceStopRelaunch",
        "retry_relaunch" => "instancesRetryRelaunch",
        _ => return Err(format!("There is no tool called {name}.")),
    };
    a.insert("op".into(), json!(op));
    serde_json::from_value(Value::Object(a)).map_err(|e| format!("Those arguments don't fit: {e}"))
}

fn parse_target(a: &mut Map<String, Value>) -> Result<(), String> {
    let input = a.get("target").and_then(Value::as_str).ok_or("Give target as text: a link or a place id.")?;
    let target = match crate::commands::target_parse(input.to_owned()) {
        ParsedInput::Target { target } => target,
        ParsedInput::JobIdOnly { .. } => return Err("That's only a server id. Send the full server link instead.".to_owned()),
        ParsedInput::Username { .. } => return Err("That's a username. Send a roblox.com/users link or a game link instead.".to_owned()),
        ParsedInput::Invalid { reason } | ParsedInput::Unsupported { reason } => return Err(reason),
    };
    a.insert("target".into(), serde_json::to_value(target).map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    fn names(access: McpAccess) -> Vec<String> {
        listed(access).into_iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn each_level_lists_only_its_tools() {
        assert!(names(McpAccess::Off).is_empty());
        assert_eq!(names(McpAccess::Read), ["status", "recent_activity"]);
        let manage = names(McpAccess::Manage);
        assert!(manage.contains(&"launch".to_owned()) && !manage.contains(&"click".to_owned()));
        assert_eq!(names(McpAccess::Play).len(), all().len());
        for p in ["screenshot", "click", "hold_keys", "press_key", "look"] {
            assert_eq!(need_of(p), Some(McpAccess::Play), "{p}");
        }
    }

    #[test]
    fn calls_above_the_level_are_refused() {
        assert!(allowed(McpAccess::Off, "status").is_err());
        assert!(allowed(McpAccess::Read, "status").is_ok());
        assert!(allowed(McpAccess::Read, "launch").is_err());
        assert!(allowed(McpAccess::Manage, "click").is_err());
        assert!(allowed(McpAccess::Play, "click").is_ok());
        assert!(allowed(McpAccess::Play, "panic_kill").is_err());
    }

    #[test]
    fn tools_become_remote_commands() {
        let cmd = command("launch", &args(json!({ "accountId": 3, "target": "https://www.roblox.com/games/920587237/Adopt-Me" })), 5_000).unwrap();
        assert!(matches!(cmd, RemoteCommand::Launch { account_id: 3, target: crate::model::LaunchTarget::Place { place_id: 920587237, .. }, fps_cap: None }));
        let bulk = command("bulk_launch", &args(json!({ "accountIds": [1, 2], "target": "920587237", "sameServer": "pickFirst" })), 7_000).unwrap();
        let RemoteCommand::BulkLaunch { request } = bulk else { panic!("not a bulk launch") };
        assert_eq!((request.account_ids, request.delay_ms, request.same_server), (vec![1, 2], 7_000, crate::model::SameServer::PickFirst));
        assert!(matches!(command("close", &args(json!({ "id": "x" })), 0), Ok(RemoteCommand::InstanceClose { force: false, .. })));
        assert!(matches!(command("show_window", &args(json!({ "what": "restore" })), 0), Ok(RemoteCommand::InstancesShowAll { .. })));
        assert!(matches!(command("show_window", &args(json!({ "id": "x", "what": "focus" })), 0), Ok(RemoteCommand::InstanceShow { .. })));
        assert!(matches!(command("tile_windows", &args(json!({})), 0), Ok(RemoteCommand::InstancesTile { micro: false })));
        assert!(matches!(command("close_all", &args(json!({})), 0), Ok(RemoteCommand::InstancesCloseAll)));
    }

    #[test]
    fn bad_input_is_explained() {
        assert!(command("launch", &args(json!({ "accountId": 3, "target": 5 })), 0).is_err());
        assert!(command("launch", &args(json!({ "accountId": 3, "target": "not a game" })), 0).is_err());
        assert!(command("rejoin", &args(json!({})), 0).is_err());
        assert!(command("panic_kill", &args(json!({ "confirmed": true })), 0).is_err());
    }

    #[test]
    fn no_tool_can_shut_down_or_panic() {
        for t in listed(McpAccess::Play) {
            let name = t["name"].as_str().unwrap();
            assert!(!name.contains("panic") && !name.contains("shutdown"), "{name}");
        }
    }
}
