# Changelog

What changed in each RoALT release. Every release, patches included, is on
[roalt.dev/changelog.html](https://roalt.dev/changelog.html).

## 1.8.6 (2026-12-20)

### Fixed

- Efficiency mode and CPU priority work again on Windows setups that turn power throttling off,
  such as some tuned or modified Windows builds. RoALT kept logging **Could not limit Roblox:
  Incorrect function** and skipped the client's lower CPU, graphics and disk priority. If Windows
  won't put a client in Efficiency mode, RoALT now still lowers its priority.

## 1.8.5 (2026-12-18)

### New

- **Aerozine Turbo mode (Windows).** On by default with the Aerozine launcher: Roblox updates
  download in parallel, games launch directly, and connections are warmed up before you press
  Play. Turn it off in Settings, under Launch through, to fall back to Roblox's own installer
  and a standard launch.
- **Remote Desktop.** A new Windows check finds when Roblox renders on the CPU over Remote
  Desktop. **Fix** turns on the Windows policy that uses the graphics card (needs admin); it
  applies from your next Remote Desktop sign-in. Disconnecting a Remote Desktop session now
  counts as locking Windows: the vault locks if you chose that, and RoALT warns you that
  anti-AFK can't press keys until you reconnect.

### Changed

- **Faster RoALT.** Quicker start, quicker tab switching, and several accounts launch in
  parallel. Your vault database now saves changes faster.

### Fixed

- Clients that load slowly no longer get stuck on **Starting** or **Joining**. RoALT capped a
  client's CPU while it was still loading, so heavy games could take 20 minutes or more to start.
  A client's first load now runs without RoALT's CPU limits for up to 5 minutes, and the memory
  throttle never slows it.
- If you join a game on one of your accounts from another device, RoALT no longer rejoins it and
  kicks you off. The card says **Not rejoined: signed in elsewhere**.

## 1.8.0 (2026-12-16)

### New

- **RoALT for Linux and macOS (Beta).** The same app and the same vault, now outside Windows.
  - **Linux** (64-bit Intel/AMD): AppImage, deb and rpm. Roblox runs through
    [Sober](https://sober.vinegarhq.org/), and each account gets its own Sober profile. Running
    several accounts at once needs the `passt` package; without it, one Roblox window runs at a
    time. On Hyprland and Sway, previews, window layout and anti-AFK aren't available.
  - **macOS** 14 or later, Apple Silicon and Intel: one dmg. It uses the normal Roblox app and
    doesn't change it. The app isn't signed by Apple yet, so the first start needs System
    Settings › Privacy & Security › Open Anyway. Previews need the Screen Recording permission;
    anti-AFK and window layout need Accessibility.
  - Your accounts are protected by the macOS Keychain or your Linux keyring, or by a master
    password. CPU and memory limits, the Tuner's frame timing, Modpacks and the launch card are
    only on Windows. RoALT hides what your system can't do.
- **A simple mode.** Pick who's playing, pick a game, pick how to join, press Play. New installs
  start with it, with the few settings most people need: graphics, FPS limit, sound, rejoining,
  idle kicks and window layout. The **Advanced Mode** switch in the title bar brings back every
  tool and setting. If you already have accounts in RoALT, Advanced Mode stays on.
- **Aerozine launcher (experimental, Windows).** RoALT now starts games through
  [Aerozine](https://github.com/inspectsoftware/Aerozine), our own open source launcher. A card
  shows the game while it loads and goes away once you're in. To launch the way RoALT did before,
  pick **Roblox's launcher** in Settings, under Launch through.
- **Developer settings.** Settings › Developer holds AI agents (MCP), which moved there from Remote,
  and the Remote relay. Every build can now use a relay you host yourself.
- **Turn the master password off.** Press **Disable…** in Settings › Security, or tick
  **Don't ask again on this PC** on the unlock screen. Your Windows, Mac or Linux sign-in then
  protects your accounts.

### Changed

- **Play on the Roblox website opens Roblox's own launcher again.** RoALT no longer handles those
  links. If it did on your PC, it hands them back once and tells you.
- **Roblox opens on your main monitor.** Pick another one on Play; the choice now also counts with
  window layout off. If you had picked a monitor before, pick it again.
- **No more colour per account.** Accounts use their automatic colour. Group colours stay.

### Fixed

- Roblox's background copies no longer leave icons behind in the Windows tray after a launch.
- The search box in Settings no longer has its outline cut off.
- RoALT's text boxes no longer offer browser autofill.

Thanks to [Lkasonor](https://github.com/Lkasonor), whose Linux port
([#14](https://github.com/inspectsoftware/RoALT/pull/14)) helped shape Linux support.

## 1.7.0 (2026-12-09)

### New

- **The Tuner.** Keeps your MAIN account's game smooth while alts run. It reads MAIN's real frame
  times and, when MAIN gets choppy, holds the alts back step by step, then eases them off again
  once MAIN is smooth. It learns what each alt costs on your PC. Pick Off, **Watch** (measures and
  logs what it would do, changes nothing; the default) or **Auto** in Settings › Performance ›
  Tuner, with an Aim of Strict, Balanced or Relaxed. It needs an account marked MAIN. Auto also
  gives MAIN's client priority, keeps the alts off MAIN's best cores and puts loading alts in
  efficiency mode. Fair cap and load shield keep working alongside it.
- **Tune now.** **Quick check** (about a minute) measures how much your running alts cost MAIN's
  frames. **Find my limit** launches the accounts you pick one at a time and stops at the first
  limit it hits (MAIN choppy, memory, CPU or GPU), so you know how many alts this PC really fits.
  The performance presets then use these measurements instead of estimates.
- **Picks for new alts.** When the Tuner measures that a lower FPS cap or the other graphics card
  makes alts lighter in a game, Home suggests it. **Use for new alts** applies it only to settings
  you left unset, never to MAIN or Full quality accounts. Remove picks in Settings › Performance.
- **New Home.** With a MAIN marked, MAIN gets its own stage at the top: its picture, FPS, 1% low,
  frame-time graph and what's slowing it. The alts stay in the card grid below, and the Tuner sits
  in a side panel (a strip on narrow windows). Without a MAIN, Home looks as before. "Make MAIN"
  is in a client's menu.
- **Frame timing.** Real FPS and 1% low for every client, on cards and in Monitor, read from the
  frame events Windows already logs (the same data PresentMon uses), without touching the client.
  Windows needs one-time access: press **Allow** in Settings › Performance › Frame timing, then sign
  out of Windows and back in. Clients drawing with Vulkan or OpenGL send no frame data.
- **Graphics card per account.** On PCs with two graphics cards, such as gaming laptops, an
  account's Overrides tab can ask for **Power saving** or **High performance**, to keep alts off
  the fast card. Roblox makes the final choice; the card shows the one it really uses.
- **AI agents (MCP).** AI apps like Claude or Cursor can see and run your clients through RoALT.
  Off by default; Settings › Remote › AI agents (MCP). **Read** shows accounts, clients and
  activity, **Manage** also launches, rejoins, moves and closes clients, and **Play** (asks first)
  also takes screenshots, clicks and presses keys in a client. Copy the config or the Claude Code
  command from the same row. Clients under Take control and locked accounts are refused, an agent
  only plays while you've been away from the mouse and keyboard for 10 seconds, and every action
  shows in Activity. Roblox's rules ban bots: Play is at your own risk.
- **Locked accounts.** When Roblox locks an account for suspicious activity or wants a human check,
  RoALT now notices it at launch, in the client and on sign-in checks, and stops relaunching,
  restarting and batch-launching it. **Unlock on roblox.com** opens it in Browse; once it's
  unlocked, it goes back to normal.
- **Tuner alert (off by default).** Discord and phone alerts can tell you when MAIN stays choppy
  with every alt held back, and when Find my limit ends (Discord › Tuner: MAIN choppy). The Remote
  dashboard shows the Tuner's state and MAIN's FPS.

### Changed

- **Background clients go easier on the disk.** Efficiency mode now also gives a client low disk
  priority, so alts get in the way of MAIN's loading less.
- **Smarter core placement.** With auto-spread on, background clients on Ryzen CPUs with two core
  dies stay inside one die, and RoALT knows which cores are best (the 3D V-Cache die, or Intel's
  P-cores) for the Tuner to keep for MAIN.
- **Anti-AFK timing varies a little.** Presses now land up to 20% early instead of at a fixed
  interval.
- **Roblox leftovers cleaned up.** At start, RoALT deletes temporary folders that closed Roblox
  clients left behind.

## 1.6.0 (2026-12-07)

### New

- **Sign in again, one after another.** When accounts need a new sign-in, Accounts and a Home
  notice offer Sign in again with their count. Each one opens Roblox's sign-in with the username
  filled in, and alias, groups and MAIN stay as they were. Signing in as another account is refused
  and changes nothing. The tray tooltip counts the accounts and clients that need a look.
- **Sign out other sessions.** An account's menu in Accounts can end every other sign-in of it:
  web browsers, other tools and exported cookies. RoALT gets a new cookie and keeps working.
  Accounts with a client running are skipped.
- **Refresh sessions (off by default).** Gets each signed-in account a new session every 3 days,
  so its cookie doesn't run out. Accounts with a client open are skipped. A refresh ends any copy
  of the old cookie you exported or shared. Turn it on in Settings › Security › Refresh sessions,
  shown while Watch sign-ins is on.
- **Banned and warned accounts.** Sign-in checks now notice when Roblox's moderation bans or warns
  an account. Accounts shows a tag and a "Banned or warned" filter, a warned account offers Open on
  roblox.com, Discord is told, and batches and auto-rejoin skip banned accounts.
- **Security checkup.** An account's details check 2-step verification, recovery (a verified email
  plus a phone or a passkey), the email and an account PIN, each OK, Missing or Unknown, with a Fix
  on roblox.com button. It's open for MAIN accounts and under More details for alts, and replaces
  the 2FA and Email badges.
- **Streamer mode.** The eye in the title bar, or Settings › Security › Streamer mode, shows
  aliases (or "Account 5") instead of account names and blurs headshots, Robux, limiteds and the
  Robux history. Browse and the Remote dashboard aren't masked.
- **Name Roblox windows (off by default).** Each client's window title shows its account, like
  "Alt 3 · Blox Fruits - Roblox", so the taskbar and Alt+Tab tell them apart. Pick Alias or
  Username in Settings › Launching › Name Roblox windows.
- **Next and previous client keys.** Settings › Shortcuts › Global keys › Next client and Previous
  client bring each client to the front in turn. A minimized one is minimized again as the cycle
  moves on.
- **Select several clients on Home.** Ctrl+click, Shift+click or Ctrl+A selects client cards, and
  a bar restores, minimizes, takes control of, sets limits for or closes just those.
- **Countdowns on client cards.** A card shows what comes next: "Anti-AFK in", "Restarts in",
  "Closes in" or "Tries again in". Compact cards show it on hover.
- **Plain words for Roblox's errors.** Disconnect codes read as plain words on client cards, in
  Crash history and in Discord, with Roblox's own line on hover. Auto-rejoin follows each one: a
  shut-down server is rejoined on another server, connection and Roblox service problems wait
  longer first, and a ban from the game, a join from another device or leaving the game isn't
  rejoined, with a note saying why. Some come with a fix, such as Turn on anti-AFK.
- **Rejoin the same server.** An account's Overrides tab in Accounts, or its group's defaults, can
  send auto-rejoin back to the same public server after a disconnect. If it's gone or full, the
  next try joins the game.
- **Rescue after a failed teleport.** When a client's teleport fails, auto-rejoin sends it to the
  server the other accounts launched into the same game are in.
- **Outages.** When 3 or more clients drop within 30 seconds, RoALT treats it as an outage: one
  notice and one Discord line instead of one per account, Home says since when it's down, and
  relaunches keep trying for up to 12 hours instead of 1. One more line says when it's back.
- **Keep the PC awake (on by default).** While RoALT looks after clients, Windows doesn't sleep on
  its idle timer. If the PC sleeps anyway, waiting relaunches try again right after it wakes and
  Discord gets one line. Turn it off in Settings › Launching › Keep the PC awake.
- **Rejoin stuck clients (off by default).** Catches a client left on a reconnecting or error
  screen while its window stays open, and rejoins it. Turn it on in Settings › Launching › Rejoin
  clients stuck out of a server.
- **Restart clients for Roblox updates (off by default).** When a Roblox update holds up a
  relaunch, RoALT waits until nobody has used the PC for 10 minutes (or it's locked), closes every
  client, updates Roblox and starts each one again where it was. Only for Roblox's own install.
  Turn it on in Settings › Launching › Restart clients for Roblox updates.
- **Multi-instance per Roblox build.** Settings › Launching › Multi-instance says whether it worked
  on the current Roblox build, and Home warns when a build closes a client as another one starts.
- **Close all clients at a set time.** Settings › Launching › Close all clients at closes every
  client at the time you pick, with no rejoin, also after RoALT restarts.
- **Activity log.** Crash history has an Activity tab: games joined, drops, relaunches, sign-in
  trouble, outages, wake-ups and more, kept for 14 days with or without Discord. Filter it by
  account and kind, or export it as CSV.
- **While you were away.** After 2 hours or more away (Windows locked or RoALT in the tray), Home
  sums up each account's drops, rejoins and restarts. The Discord page can also send a Night report
  once a day at a time you pick (off by default).
- **Before you walk away.** While clients run, Home warns about what could go wrong overnight:
  auto-rejoin off, no Discord alerts, accounts that need to sign in again, nearly full memory, a
  pending Windows restart or a waiting Roblox update.
- **Taskbar progress.** RoALT's taskbar button fills as a batch launches, turns yellow when Roblox
  slows it down and red when it stops, and shows an orange dot while a client waits to rejoin.
- **Waiting for room.** When the PC's memory is nearly full and one more client wouldn't fit, a
  launch waits and says why instead of starting a client that crashes. Full quality accounts still
  launch.
- **Load shield (off by default).** While a client loads into its first game, the others get half
  their fair CPU share. The client in front, clients you took control of and Full quality accounts
  run free. Turn it on in Settings › Performance › Load shield.
- **Close the newest alt on high memory (off by default).** While the PC's memory stays over the
  share you set (80 to 98%), RoALT closes the newest alt, one a minute, and doesn't rejoin it. MAIN,
  Full quality, held, loading and front clients are never closed. Turn it on in Settings ›
  Performance › Close the newest alt on high PC memory.
- **Performance and efficiency cores.** On CPUs with both, Spread clients over CPU cores puts
  background clients on the efficiency cores first, and a client's limits show which core is which.
- **Background clients yield the GPU.** Clients in efficiency mode also get a lower GPU priority,
  leaving more for the one you play.
- **Game rules.** A preset's review can now apply it to one game, so clients launched into that game
  get it. Settings › Performance › Game rules lists them. An account's own profile still wins.
- **Measured room.** Measure in Settings › Performance › For this PC is saved for the preset in
  use, and its card then reads "Room for about N (measured)".
- **Windows check.** Settings › Performance › Windows checks the page file, the power plan and Game
  Bar's background recording. The power plan and the recording have a Fix button with Undo.
- **From your history.** For this PC suggests changes from what happened lately: anti-AFK in time
  for a game whose idle kick keeps hitting, or lighter graphics for a group with memory restarts.
- **RoALT's own cost.** With clients running, Monitor shows how much memory RoALT and the processes
  it started use, Browse included.
- **Command palette.** Ctrl+K searches pages, settings, favourites, recent games, running clients
  and actions.
- **Paste a link anywhere.** Ctrl+V with a Roblox link, place ID or @username outside a text field
  fills Play without launching.
- **Find a game by name.** Typing in Play suggests your favourites, recent games, and Roblox games
  and players. Enter fills the field, and Ctrl+Enter still launches.
- **Undo instead of confirm.** Removing accounts, favourites or groups happens at once, with Undo on
  the notice for 8 seconds. Removing a MAIN account still asks first.
- **Favourites bring their own performance.** A favourite's Performance option puts a preset or
  this PC's current settings into Settings each time it's launched with one click (Home's Play now,
  the tray, its key, Remote). The change stays.
- **Favourite shortcuts.** A favourite's menu can add a shortcut to the desktop or the Start menu
  that launches it, also while RoALT is closed. RoALT's taskbar menu lists your tray favourites and
  Close all clients. From a command line, `RoALT.exe play --favourite-id N` and
  `RoALT.exe close-all` do the same.
- **Automatic backups.** Settings › Data › Automatic backups saves a password-locked .roalt backup
  every day or week to a folder you pick and keeps the newest ones. Test restore checks that the
  newest one opens.
- **Settings and favourites file.** Settings › Data › Settings and favourites file exports your
  settings, groups and favourites for another PC, without cookies, the webhook or Remote keys.
  Importing shows what changes first.
- **Slower password guessing.** After 3 wrong master password or recovery code tries, each next try
  waits longer, up to 5 minutes, also after RoALT restarts. The next unlock says how many wrong
  tries there were, and Discord can be told (Wrong vault passwords, off by default).
- **Vault activity.** Settings › Security › Vault activity lists wrong tries, cookie reveals, copies
  and exports, backups, master password changes and Remote devices paired or removed.
- **Verify this copy.** Settings › About › Verify this copy compares RoALT.exe with the hash GitHub
  lists for its release, and can look it up on VirusTotal. Releases list that hash from 1.6.0 on.
- **Alerts on your phone (off by default).** Turn on Settings › Remote › Send alerts to paired
  devices, then switch on alerts for the PC in the Remote dashboard. The alerts you picked under
  Discord arrive as phone notifications, end-to-end encrypted, and an Inbox in the dashboard keeps
  them. The dashboard's client cards also show the same countdowns as Home.
- **RoALT's own requests.** Settings › About lists every outside host RoALT itself contacted since
  it started, by host name only.

### Changed

- **A new database format.** 1.6.0 upgrades RoALT's data, and 1.5.x can't open it afterwards.
  From now on RoALT keeps a copy of the database in `%LOCALAPPDATA%\RoALT\snapshots` before each
  upgrade (the newest three), and the README explains how to go back with one.
- **Timed restarts take turns.** With Restart clients every set, clients restart one at a time,
  spread out and never while another one loads, so a client may run up to about twice as long.
- **An account's own Sign in again button** now opens Roblox's sign-in the same way, not Browse.
- **The start-up logo ends when RoALT is ready**, after 3 to 5 seconds instead of always 5.

### Faster

- **Start-up** takes up to 36% less time, and less code loads before the first screen.
- **Switching pages** is about 40% faster, and opening Settings much faster.
- **Home and Monitor** do about 65 to 75% less work while clients run, and the seasonal snow about
  73% less.
- **Long account lists** (300 accounts) take about half the work.
- **Online status, clean-up and background reads** take a fraction of the time they did.

## 1.5.1 (2026-12-01)

### New

- **Seasonal touches.** From November 30 to January 6, RoALT gets a snowflake logo, a snowy
  start-up and light snow behind the app. The snow holds still while RoALT isn't in front. Turn it
  off in Settings › Appearance › Seasonal touches.
- **Frost theme.** A new built-in theme with an icy blue accent, next to Midnight, Sakura,
  Terminal, Ocean and Paper.
- **A window edge.** RoALT's window now has a thin edge in your accent colour while it's in front,
  fading to a faint line when it isn't. It's hidden while the window is maximized.

### Fixed

- **The start-up logo no longer jitters** when the window grows back to maximized.

## 1.5.0 (2026-11-30)

### New

- **Rich Presence your way.** The Discord page can now change the activity word (Playing,
  Watching, Listening to, Competing in), what shows next to your name in member lists, separate
  lines while idling, the picture (RoALT logo, the game's icon, your own link, or none) and its
  hover text, and two buttons of your own. New placeholders: `{ingame}` (accounts in a game) and
  `{games}`. Quick looks give you a starting point, a live preview shows what Discord shows, and
  "Only while in a game" hides it the rest of the time.
- **Pick the layout's monitor.** With two or more monitors, Play › Window layout lets you choose
  which one the clients are laid out on. If that monitor is unplugged, RoALT's own is used.
- **Remember each account's spot.** Turn it on under Play › Window layout and every account goes
  back to the same spot, also after RoALT restarts. Spots of accounts that aren't running stay
  empty.
- **VPN hint.** When Roblox refuses a sign-in (error 403), asks for a human check, limits requests
  or can't be reached while a VPN is on, RoALT says so and suggests trying without it or leaving
  Roblox and RoALT out of it (split tunneling).

### Changed

- **One human check no longer stops a batch.** That account fails, the rest go on more slowly, and
  only a second refusal or check in a row stops the batch. Accounts that need a check get a Sign in
  again button in the launch progress.
- **Closing Roblox closes it completely.** When a client ends, RoALT also closes the idle copy
  Roblox leaves in the tray.

## 1.4.0 (2026-11-25)

### New

- **RoALT Remote (off by default).** Watch and manage your clients from your phone or another PC
  at [remote.roalt.dev](https://remote.roalt.dev/). Turn it on in Settings › Remote, click Pair
  device, and scan the QR code or type the 8-character code. Nothing connects until you do.
- **You approve every device on the PC.** A code pairing also shows a 6-digit code on both
  screens: approve only when they match. Every new pairing shows a notice, a second device trying
  the same code stops the pairing, and a PC takes up to 64 devices.
- **New devices can only watch.** View shows your clients, live previews, the monitor and crashes.
  Give a device Control in Settings › Remote and it can also launch accounts and favourites, close
  and arrange clients, change limits, stop every client, schedule a shutdown, and tap, steer and
  press keys inside a client. Control can spend Robux and trade items in game, so give it only to
  your own devices, and never show the QR code or the pairing code on a stream or to a "helper".
- **End-to-end encrypted.** What the PC and the device send each other is encrypted on one and
  opened only on the other. Cookies, vault passwords, recovery codes, account notes and launch
  arguments never leave the PC.
- **The relay** at `wss://remote.roalt.dev/ws/remote` only passes the encrypted traffic on. It sees
  IP addresses, the PC's RoALT version, when the PC is online, how many devices connect and how much
  they send. See
  [Safety and privacy](https://github.com/inspectsoftware/RoALT#-safety-and-privacy) and the
  [Remote threat model](https://github.com/inspectsoftware/RoALT/blob/main/docs/REMOTE_THREAT_MODEL.md).
- **Always in view.** A title-bar pill shows which devices are connected, and Revoke removes a
  device for good. Remote can pause itself on Public networks.
- **No stuck input.** Held keys, the camera drag and touches are let go when the device goes quiet,
  Windows locks, or the device loses Control. A RoALT too old for the relay is told to update.
- **Hall of fame.** The app menu thanks the contributors and beta testers who helped build and
  test RoALT, with their Discord usernames one click from your clipboard.

### Fixed

- A client no longer stays on "Starting" while its game runs. Roblox can keep an idle copy of
  itself in the tray and hand the next launch to it; RoALT now closes that idle copy before it
  launches. Copies that are in a game are left alone.

## 1.3.0 (2026-11-20)

### New

- **First-run setup.** New users get a short setup: language and look, how the vault is unlocked
  (Windows sign-in or a master password), what RoALT is for (several accounts at once, keeping them
  online), and the first account. A quick tour of Home, Play, Accounts and Settings follows.
  Settings › About › Setup and tour runs it again.
- **Take control.** Tick it in a client's menu on Home and RoALT leaves that client alone until it
  closes: no auto-rejoin, restarts, anti-AFK, CPU limits or window layout. The window is restored,
  unmuted and brought to the front. Untick it to hand the client back.
- **Lighter previews.** Home's previews can be turned off or run at 1 FPS. Capturing no longer
  waits on the GPU, all previews together are capped, and they slow down while RoALT isn't in
  front. On Windows 10 previews only redraw when something changes. For a busy PC, the advice
  suggests Off.
- **Quit question.** Closing RoALT while it looks after clients now asks whether to keep it running
  in the tray, since quitting stops auto-rejoin, restarts and anti-AFK.
- **Lock when Windows locks.** Win+L, the lock screen or sleep locks a master-password vault too
  (Settings › Security). It stays open while clients run that rely on auto-rejoin, restarts or
  anti-AFK. If anti-AFK can't press because Windows is locked, Discord is told.
- **News switch.** News on Home can be turned off in Settings › About; RoALT then asks GitHub, the
  DevForum and Roblox's newsroom nothing.
- **Discord.** Choose when the ping fires: urgent alerts only, or warnings too. Rich Presence can
  show or hide the game, the account count, the elapsed time and the buttons, with your own two
  lines of text (`{game}`, `{count}`).
- **Limits for all clients.** A client's limits dialog can apply its limits to every running
  client at once.
- **Group defaults** can also clear the overrides of the group's accounts, so the group's values
  apply to them.
- **More Roblox share links** fill in Play: friend game invites, shared servers, shared private
  servers, game links and player profiles.
- **Hotkeys** are set by pressing the keys, with a button to clear one.

### Changed

- **Removed:** Clips, Trades, Outfits, owning or buying private servers, and the Friend requests
  view. Joining private servers by link, the Servers page's Private tab, "Make friends" between
  your own accounts, Limiteds and Browse's purchase lock stay.
- The sign-in window now only allows Roblox, Google and Apple sign-in pages, and Browse only
  roblox.com. The sign-in uses its own browser profile, which is wiped afterwards.
- Exported cookie files are deleted when RoALT quits (and still after 10 minutes), and their folder
  is readable only by you.
- Applying a performance profile to all accounts also clears groups' FPS caps that are higher
  than the profile's.
- Clearer error messages when Roblox refuses or doesn't answer a request.
- The Add account dialog leads with Roblox's own sign-in; cookie, bulk and import are one click
  further.

### Fixed

- A client waiting to be restarted after a crash is no longer forgotten when you switch language.
- Two settings changed at the same moment no longer undo one another.
- Restoring a backup's settings can no longer freeze RoALT's window.
- Anti-AFK's help texts now describe what it does: an F13 press while you're away, and a minimized
  client is restored for it and minimized again.
