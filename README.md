# VC Menu VI

Small Rust native-first trainer for **offline Story Mode, Scarlett 1.0.2.1** (timestamp
`6AF783D4`, image size `0B06D000`). A new project, not a fork of the Menyoo feature tree.

## Build and install

Windows x64, Rust 1.88+ (MSVC toolchain), Visual Studio C++ Build Tools, CMake
if needed by MinHook.

Run `build.cmd` from Explorer or PowerShell (with the stable MSVC Rust toolchain installed):

```powershell
.\build.cmd
```

The script builds the Windows x64 release and copies the resulting `dxgi.dll`
into the repository root only after a successful Cargo build. A failed build
returns a nonzero exit code; an existing root DLL may be from an earlier build.
The original Cargo output remains in `target/x86_64-pc-windows-msvc/release/`.

Copy the root `dxgi.dll` beside the actual
DXGI-loading game/host executable. Back up any existing local DXGI proxy;
do not overwrite another mod. No loader, assets or RVA JSON is required.
Copy `vc-menu-vi.ini` beside `dxgi.dll` to customize startup, input and experiments.
The standard menu works without it; a default INI is created if missing.
The proxy forwards the 19 known DXGI exports to the system DLL. It does not
chain other proxies. Delete the local DLL after closing the game to uninstall.
Set `[menu]` / `enabled = false` in `vc-menu-vi.ini` before launch to use forwarding only.

By default, Insert opens/closes the menu; Up/Down navigates, Enter or a mouse click
selects, Left/Right edits a capacity draft in steps of five, Enter applies it.
Backspace or the Back row returns to the parent menu with the submenu entry selected.
Backspace at the root closes the menu. Insert preserves the current page and selection
when closing/reopening. Native discovery starts on the first opening. If the
supported image is not yet mapped, restart and open the menu after loading
the game. The UI is a nonactivating Win32 tool window **inside the host
process**, not an injected DX12-rendered overlay: use windowed/borderless mode.
The redesigned menu uses a dark Vice-inspired palette, gradient banner, player badge,
breadcrumb/target context, selected-row accent, right-aligned values, separate ON/OFF
indicators, and distinct read-only/disabled rows. The window height adapts to the number
of visible entries (up to nine); it stays within the host when there is enough room.
Text is ellipsized within its own bounds and the status area is wrapped. Three built-in
themes, uniform 75–150% scaling and left/right anchoring are configurable in the INI.
The same scaled coordinates are used for rendering and mouse hit testing.
Mouse clicks on the two adjustment arrows edit the highlighted field; the remaining
row area retains normal selection/confirmation. Mouse clicks must match the painted
page and player. GDI fonts are cached on the UI thread, and repainting uses a temporary
compatible bitmap/DC with direct-paint fallback and explicit resource cleanup.
No new hook, overlay dependency or game-native call is needed for the visual changes.
Holding a directional key repeats after 350 ms, then every 75 ms by default. Confirm, back and toggle
remain single-press actions; repeats stop on loss of focus or closing the menu.
The seven bindings and directional repeat behavior are configurable in the INI.
A dedicated Win32 keyboard hook consumes only the configured seven keys
when the actual host window is foreground and the menu is open (the toggle also opens it).
Unrelated keys, modifier shortcuts, injected input and other applications pass through.
Captured presses and releases are paired; changing foreground windows drops capture.
If hook installation fails, the previous polling mode remains available. To disable
capture, set `[menu]` / `capture_keys = false` in `vc-menu-vi.ini` before launching the host. This only filters
normal Windows keyboard input; raw input, DirectInput, controller input and emulator
specific paths may still require separate testing. Windows may silently remove a timed-out
low-level hook; restart with capture disabled if keyboard navigation stops.
Fullscreen-exclusive display, controller support and automatic per-monitor DPI handling
are not implemented. Manual scale_percent changes the menu only, not host DPI.

## Optional configuration

`vc-menu-vi.ini` is loaded once after the first successful DXGI factory call, before the trainer UI or keyboard hook starts. It is located beside the actual loaded `dxgi.dll`, regardless of the working directory. If missing, a default template is created without overwriting an existing file. The build artifact also contains the template. The normal menu works without a pre-existing INI. Existing experimental pages and actions are enabled by default except extra weather; set individual INI flags to false to disable them. Edit the file with the host closed and restart to apply changes.

```ini
[menu]
enabled = true
theme = vice
scale_percent = 100
anchor = left
capture_keys = true
repeat_navigation = true
repeat_delay_ms = 350
repeat_interval_ms = 75
double_confirm_weapon = true
double_confirm_spawn = true
confirmation_timeout_ms = 5000

[keys]
toggle = Insert
up = Up
down = Down
left = Left
right = Right
confirm = Enter
back = Backspace

[features]
forward_teleport = true
vehicle_spawn = true
weapon_acquisition = true
nearby_vehicle_lock = true
nearby_vehicle_entry = true
nearby_vehicle_radius_m = 6

[experiments]
fitness_saved = true
fitness_native = false
focus = false
buffs = true
infinite_clip = true
weather_extra = false
diagnostics = true
```

`enabled = false` keeps System32 DXGI forwarding but skips trainer initialization, including the UI, keyboard hook and native discovery. `capture_keys = false` keeps the menu available through polling; navigation keys are not intercepted. Both settings default to `true` when absent, including in older INI files containing only `[experiments]`. All runtime switches are configured in the INI rather than environment variables.

Appearance keys under `[menu]`: `theme = vice | midnight | classic` (pink/violet, neutral/violet, blue; default vice), `scale_percent = 75..150` (integer, default 100), and `anchor = left | right` (default left). Theme/anchor names are case-insensitive. Missing keys retain the previous design at 100% on the left. Font sizes, hit areas, row geometry and the buffered client scale together; positions use the selected edge of the foreground host window, including monitors with negative coordinates. Large scales may exceed a very small host window; choose a lower percentage. Appearance changes apply after restarting the host and require no rebuild. Invalid or duplicate settings follow the existing whole-file recovery policy.

`repeat_navigation = false` makes directional navigation single-press. `repeat_delay_ms` (100–2000) sets the delay before repeat and `repeat_interval_ms` (40–1000) sets the interval. The defaults are 350/75 ms; actual timing is limited by UI polling and scheduling.

`double_confirm_weapon` and `double_confirm_spawn` independently control whether acquiring a firearm or spawning a vehicle requires a second explicit confirmation. Both default to `true`. Setting either to `false` permits one explicit activation; it never enables automatic actions or bypasses native, worker, player or transaction checks. `confirmation_timeout_ms` accepts 1000–15000 (default 5000). A pending confirmation binds the exact player and action parameters and is cleared by selection/navigation changes, unavailable actions, timeout, menu closure or foreground-host changes. Keyboard confirmation never repeats while held. Mouse clicks require the same visible foreground host and are refused after a player/page change.

`[keys]` remaps toggle, four directions, confirm and back in both keyboard-capture and polling modes. Missing bindings keep their defaults; each virtual key must be unique, including defaults for omitted entries. Key names are case-insensitive: Insert, Delete, Home, End, PageUp, PageDown, Up, Down, Left, Right, Enter, Backspace, Escape, F1–F12, Numpad0–Numpad9, NumpadAdd and NumpadSubtract. Numeric keycodes, modifier combinations, mouse buttons and letter/number-row keys are not accepted. Numpad digit bindings require Num Lock for their digit virtual-key codes. The menu footer shows the selected bindings; confirmation prompts refer to the Confirm action. The rest of the documentation uses default key names.

`[features]` controls the now regular forward teleport and road vehicle spawn actions. Both default to `true`; set either to `false` to disable and hide it. Older INIs may keep `forward_teleport` and `vehicle_spawn` under `[experiments]` as legacy aliases (their explicit values are preserved). To migrate, move the keys to `[features]` and do not leave duplicate definitions. `nearby_vehicle_lock` enables the on-foot fallback for Lock/Unlock vehicle, default on. `nearby_vehicle_entry` enables the new explicit on-foot seat-placement path independently of nearby locking, default on. `nearby_vehicle_radius_m` is a shared 2–12 m integer, default 6. No config automatically executes a spawn, teleport, seat entry or lock change.

Set only the needed experiment flags to `true`. The new `weather_extra` key under `[experiments]` defaults to `false` (including existing INIs without the key). `fitness_saved` controls the optional Statistics / Fitness levels (saved) editor; `fitness_native` is a retired compatibility key: both true and false are accepted, but capture/replay cannot be enabled. `focus` (default false) enables only read-only ability diagnostics; the failed Focus refill has been removed. `infinite_clip` enables its own test. `weapon_acquisition` is now a regular `[features]` switch; its legacy `[experiments]` spelling is accepted with the same value. `buffs = true` exposes Apply/Remove all buffs directly in Player, and diagnostics export in Experiments. `diagnostics` exposes the export-only menu if no other tests are enabled; enabled test pages always retain diagnostic export. Feature and experiment switches do not execute actions automatically. The opt-in [assists] launch profile is the only exception; see below. Boolean values must be `true` or `false`; missing settings use their defaults (menu, capture and regular optional features on, default keys/repeat, existing experiments on except Focus diagnostics and extra weather). Unknown/duplicate settings, conflicting bindings, out-of-range values, malformed or unreadable files reject the entire configuration: the regular menu remains available in polling mode using default keys, and optional features (including nearby lock) and all experiments are disabled. A warning is shown on the root menu; the original config is preserved. No live reload of manually edited settings while the game is running.

## Initial scope

- Player: refill health/stamina/body vitals together; individual refills are in Health / appearance. The failed Focus refill is removed;
  verified wanted clear; one-shot invincibility toggle with damage-flag readback.
  Optional Apply/Remove all buffs (test) directly in Player, gated by `buffs`. Individual Health and Stamina refills are under Health / appearance; Refill all vitals remains on Player.
- Player / Automatic assists: auto refill health, stamina and body vitals,
  auto clear wanted; default OFF, scoped to one current protagonist.
  Enable all survival assists enables health, stamina and body vitals together
  after preflight and immediate readback; existing wanted/ammo choices are preserved.
  The ammo assist is in Equipment only; Disable all auto assists stops every mode,
  including while another game job is pending or the protagonist is unavailable.
- Statistics: four distinct 0–100 capacity ranks, automatically refreshed; display one value when all four backing values agree. Capacity shortcuts retains manual refresh, edit step, Boost +10 and Max all.
- Optional Statistics / Fitness levels (saved), enabled by `fitness_saved`: edit saved Strength (1–5), Cardio
  (1–4), Focus (1–4), or Max all Fitness levels. Left/Right changes a draft;
  Enter applies it. Refresh is independent of capacity ranks.
- Statistics / Cash Transaction: read the active character's balance and add
  a selected $100–$1,000,000 amount (multiples of $100) using the game-owned reward
  transaction worker (not a direct cash write). Left/Right selects amount steps
  of $100/$1,000/$10,000/$100,000 and changes the amount; Enter on Add submits it.
- Vehicle: service (repair, clean and refuel in one action), Maintenance submenu for individual repair, clean and refill fuel,
  start engine, upright stopped road vehicle, auto repair pinned to
  the current vehicle, access/protection submenu (invincibility, tyre protection,
  lock/unlock current or nearby vehicle, select any readable free seat in the current or nearby stopped road vehicle).
  Repair reads and verifies engine, body and tank health on the Scarlett 0–1 scale.
  Spawn vehicle offers the user-tested road vehicle catalog and checked single-request workflow.
- Teleport: waypoint, near the available other protagonist (on foot), forward 5 m, four persistent saved positions per protagonist, return
  to the last teleport departure, and manual X/Y ground teleport
  for the active character, cancel. Collision streaming,
  bounded ground query, identity checks and post-move position readback.
- Equipment / Weapons: readback-checked refill of the current owned firearm reserve and optional automatic reserve
  ammo refill. Max owned firearm reserves uses the reported maxima of owned
  valid catalog firearms (50 conventional firearm candidates), deduplicated by ammo type.
  Ammo types lists distinct runtime ammo pools of owned firearms, with editable
  reserve floors and a max action for each shared pool.
  Normal reload is deliberately omitted.
- World: sampled game clock, selectable hour/minute, apply selected time or quick 12:00/00:00; Weather submenu with sunny, overcast, fog, clear override, readable transition names and optional live rain/wind/snow readings. Extra weather requests are hidden unless explicitly enabled.
- Experiments / Diagnostics: saved Fitness editor, special ability readback and diagnostic event export. Weapon acquisition and no-reload tests are in Equipment. Native Fitness capture/replay is removed.
- Automatic Lucia/Jason detection; no raw ped pointer passed as a native GUID.

No permanent automatic proof/inventory flag overrides in the regular menu or arbitrary weapon grants (single-firearm acquisition is separate),
model changer, GPU sculptor, graphics effects, memory editor or script loader.
Invincibility changes one flag on the selected entity; it is not automatically
reapplied or restored on protagonist/vehicle changes. Toggle back if needed.
Statistics edits persist via paired save-stat natives and may partially apply
if a later native fails. Fitness levels are not the capacity ranks.
Waypoint and forward teleport have been reported working by the user. This does not verify every destination, vehicle type or transition; use offline free
roam, not missions, interiors, aircraft or boats for ground moves.
Streaming focus is cleared on completion/cancellation; if cleanup fails,
cancel again in gameplay or restart. No native can run while script updates
are paused. Other experimental actions remain unverified and require explicit activation.

## Design

```text
src/dxgi.rs       System32 proxy and lazy menu bootstrap
src/menu.rs       styled, buffered Win32 UI
src/resolver.rs   pure PE runtime-function/native-stub pattern resolver
src/native.rs     exact-build detection, dynamic hash cache, native call frame,
                  MinHook script UpdateAll dispatcher, single bounded mailbox
src/trainer.rs    small typed action set
src/assist.rs     opt-in, bounded native resource maintenance
src/equipment.rs  checked, deduplicated ammo refill for owned catalog firearms
src/acquisition.rs opt-in known-build single-firearm inventory transaction test
src/config.rs      immutable INI startup/input settings and opt-in experiments
src/stats.rs      active-character rank and save-stat readback
src/cash.rs       isolated Scarlett reward transaction backend
src/teleport.rs   bounded native streaming job, per-protagonist location slots
src/experiments.rs bounded diagnostic event log and export (no native observer)
```

No per-native RVA table: the resolver scans the mapped PE exception directory
and executable .text snapshot, rejects ambiguous hashes and ambiguous
UpdateAll signatures, requires core handlers and revalidates the entry
fingerprint before native invocation. The scanner is still specific to the
known build and stub pattern. No TLS spoofing, direct game-state writes or
native calls from the menu thread. The dispatcher captures a Story Mode GUID
and character before queueing, expires stale requests, and checks the target
again on the script-update thread. Health, stamina, armor and focus check
readback; requests with no reliable readback are labeled issued, not verified.

## Status and limitations

The Windows CI workflow builds and tests the source. User gameplay feedback reports road vehicle spawn and forward 5 m teleport working (2026-12-02); waypoint teleport was also reported working previously. This is limited user testing, not independent verification of every supported model, destination, player state or build. Other features require separate gameplay validation.
The Xbox native context (including return-cell count), prototype and
script-update context are based on previous research, not a new verification.
A resolved hash does not establish a correct ABI; native calls can crash the
game. Use a backup save and the supported offline build only. No online-mode
support, bypasses, injection loader or anti-cheat evasion. Hook and original
trampoline stay resident until process exit. Do not unload the DLL live.
The resolver tests use synthetic PE-stub data; they do not prove live behavior.

Sources and licensing: [THIRD_PARTY.md](THIRD_PARTY.md).

### Cash transaction exception

Cash is deliberately not advertised as a pure native implementation. It ports the previously working Menyoo/gta6master reward submission path for Scarlett 1.0.2.1, with three pinned internal workers and two data RVAs isolated in `cash.rs`. They are validated against the title image, executable pages, PE unwind entries (leaf exception only for the two getters), entry fingerprints, vtable and transaction sentinel. Optional worker validation failure disables cash without disabling normal natives. No RVA file is needed. The reward request is 0x40 bytes and the game worker is documented to copy its payload. The balance view is independent of the last reward receipt: automatic/manual balance reads cannot clear its ID/target or mark an uncertain result as confirmed. An unconfirmed receipt remains identified after the cooldown. The existing reward submission, timeout, batch limits and cooldown logic are unchanged. The trainer binds the request to the current protagonist and inventory, submits at most $100,000 per batch, waits for exact balance readback before the next batch, and never retries an unconfirmed reward. A timeout or character/inventory change stops further submission and starts a ten-second cooldown; the previous engine-owned reward may still complete. Balance readback is not a direct transaction-status query. Other trainer actions are suspended while cash is pending. No direct cash setter or arbitrary inventory editor is included. This port requires a fresh in-game test; address and layout checks cannot prove native/internal ABI safety.

### Fitness level editing (experimental)

Fitness uses the native integer save-stat getter and setter for the active protagonist's existing `currentlevel` keys (muscle, cardio, focus). The UI displays one-based levels; the internal ranges are 0–4, 0–3, 0–3. Every edit checks the exact player, current value and range, and confirms immediate readback. Max all preflights all three existing values before writing any. No live `ScriptCharacterPhysique` pointer or transition native is known for Scarlett. Independent [Save Garage research](https://github.com/NotHGM/save-garage/blob/c68c09eb40224b5f3267891cbacb59bb54771111/engine/levels.py) documents a second level/points copy, and strength quarter-level progress; changing the stats alone can be overwritten by gameplay or on load. The trainer does **not** modify that record, progression counters or workout data. Saved-stat readback does not establish an actual in-game level change or durable persistence. Back up the save and compare the Fitness app before and after the edit, normal gameplay and reload. No automatic reapplication or invented RVA is used.

### Actual Fitness progression: unresolved runtime mapping

Gameplay feedback: changing the saved `currentlevel` through the trainer does not change the in-game Fitness display. The more relevant target is the script-owned progression record, not another capacity rank or another guessed level setter.

[Save Garage's updated save research](https://github.com/NotHGM/save-garage/blob/eeb60ba6fedb1d1b9b9f1166f3b187e1845d9ad1/engine/levels.py) identifies these integer fields in the serialized `ScriptCharacterPhysique` section:

| Attribute | Level field key | Progress points field key |
| --- | --- | --- |
| Strength / muscle | `0x2C4379F2` | `0x6D5FDCAC` |
| Cardio / stamina | `0x381BD0AE` | `0xBBACAF36` |
| Focus | `0xD3DE8C6B` | `0x168792D9` |

Section key `0x46F14889`; character record keys `0x149F1B42` (Lucia) and `0x6E3C5198` (Jason). Strength also has a quarter-level progress field `0x98A91935`: the documented game-written records support level = floor(progress / 4). The observed maximum level 4 corresponds to progress 16 at the start of that level. Cardio and Focus have separate points within each level, with no established universal maximum or normalization; Focus points of 156 have been observed within a single level. Save research also identifies `numlevelups` and `numleveldowns` bookkeeping for Cardio and Focus. Writing only these generic stats is not a substitute for updating the script-owned record.

**These keys are serialization identifiers, not native hashes, RVAs, script-global indices or runtime offsets.** The current trainer has no verified live accessor or game progression transition for them. Do not treat them as addresses or reuse the retired capture/replay hook. No runtime patch is added on the basis of these keys. A future implementation needs a build-specific, independently validated script accessor or the genuine workout progression call, protagonist binding, observed point/level transition, and readback after the game updates its script state.

For an offline alternative, [Save Garage](https://github.com/NotHGM/save-garage#other-platforms-experimental) offers World / Fitness level edits that synchronize the serialized record with the stats and related progress. Its VIctory and Whiplash save support and Fitness edits are marked experimental upstream; use a copy of the save with the game closed, verify the in-game Fitness display after loading and retain the original. This is a separate tool, not a feature or dependency of this trainer.

### Manual before/after Fitness research

A newer [RAGE.Tools native database](https://github.com/ragetools/vi-natives/tree/7ff7e0fe131ff87fedc069024ea58b18fb07161b/natives/PLAYER) identifies the existing 0x5BEA2E0B99571F5A getter and 0xC9441974E6FA0BD7 setter as accessing a 37-integer character record. The named Fitness getters (e.g. 0x55413AD8FBD994C2 and 0x5E40D52A15D002D1) have low-confidence names and appear to read configuration/threshold tables rather than the live script-owned progress. The telemetry events are not progression setters. None of those new functions is called. The evidence points to the gamemodes script; inspecting a decompilation from an owned game build is the next static research route. No copyrighted game scripts are included.

Statistics / Fitness levels (saved) / Fitness progress research is an explicit, read-only comparison, independent of the retired capture hook:
1. Capture progress baseline immediately before one normal workout/activity.
2. Close the menu, finish the activity with the same protagonist, let its result settle, and compare within 30 minutes.
3. Export diagnostics directly from this page. The log contains both snapshots, all comparable slot deltas, and currentlevel/numlevelups/numleveldowns deltas for Strength, Cardio and Focus in that order. Unavailable reads stay missing; a changed slot is a candidate, not an identified Fitness point field.

The baseline is tied to the exact player GUID/character/index; replacement of the baseline is explicit. At most 37 character-slot and nine generic save-stat reads plus identity checks per requested sample, no continuous polling, new hooks, memory scan, native hashes, RVAs, or writes. The existing saved-level editor remains explicitly labeled saved-only; comparison neither verifies nor changes ScriptCharacterPhysique. Gameplay validation is still required.

### Removed Fitness native capture/replay (2026-12-02)

A user reported a whole-PC crash when starting Fitness native capture. The actual OS-level cause is not established. The prior implementation installed a second runtime MinHook detour on a game native and retained the patch even after stopping capture. This code, the original-trampoline replay helper, the UI actions, and the capture-specific dispatch scheduling have been removed from the current source, not merely hidden. The legacy `fitness_native` INI key is ignored even when true. The saved Fitness stat editor is independent and remains available through `fitness_saved`; live progression and persistence still require separate validation. The diagnostic log continues to record bounded events from explicitly executed actions, with no additional Fitness detour. Do not retry capture in an older DLL. Rebuild and replace the old proxy with the game closed; if the host remains unstable, remove the proxy and investigate the Windows system crash independently.

### Waypoint manager

Teleport & waypoints / Waypoint manager samples the active map pin and horizontal distance once per second while visible; an inactive pin is shown separately from an unavailable read. The existing direct waypoint teleport remains available. The manager's teleport and clear actions bind the displayed XY to the current protagonist and recheck the same pin on the script dispatcher. Z is not used as pin identity because 2D pins can carry a sentinel elevation. Teleport uses the existing bounded collision/ground workflow, not a new raw height-map RVA. Clear uses the corroborated SET_WAYPOINT_OFF (0xFDF2CBC60573BE17, zero argument/return cells) and verifies IS_WAYPOINT_ACTIVE becomes false; no automatic removal or retries. Samples expire after three seconds. No new hooks, memory writes, GPS setters, or automatic teleport. The clear action and new integration still need gameplay validation.

### Teleport locations and coordinates
Saved locations has four independent slots for each protagonist. Left/Right selects the slot; Save replaces that slot, Teleport loads it, Clear erases it. Locations are persisted to vc-menu-vi-locations-v1.txt beside the host executable. Disk reads/writes run on the UI thread, never the game script dispatcher. The file is size/version/range checked; invalid files or external changes detected before a write are preserved, and locations then remain session-only. Save/Clear updates memory first; check the Storage row for disk status. Previous teleport origin remains session-only. A write failure can leave the prior disk version unchanged. The file is shared by game saves in this installation, not indexed by save game. Return to previous teleport origin records the actual position immediately before an issued move, including vehicle position when occupied; it can be used after a failed move readback too. Returning also records the departure so it can alternate between two places. Coordinates samples current XYZ once per second while visible; samples expire after five seconds, and a failed read or issued move clears the position sample. Left/Right adjusts X/Y with 1/10/100/1000 m steps. The first edit pins an absolute X/Y draft that subsequent live samples cannot change. Ground teleport requires an explicit draft, not the live moving coordinates. The teleport finds ground using the same bounded streaming/readback routine as waypoint; exact Z is deliberately not user-editable. Numeric bounds are not proof that a location is inside the playable map. Use free roam, not missions, interiors, boats or aircraft. All paths require live testing.

### No reload test (optional)
With `infinite_clip = true`, the Experiments menu exposes explicit ON/OFF requests for the active protagonist using [WEAPON::_SET_PED_INFINITE_AMMO_CLIP](https://gta6.gg/natives/0x494358BE0455E1F9/) (`0x494358BE0455E1F9`, two GUID cells and a boolean, void return). No getter or live gameplay verification is available, so the trainer does not display a claimed actual ON/OFF state, repeat the write, or apply it to another protagonist. Turn it OFF before switching characters or restart the game to clear the process state. This is separate from auto reserve ammo; disabling all auto assists does not undo the test flag.

### Basic resource and vehicle controls

Clear Wanted now uses the documented `CLEAR_PLAYER_WANTED_LEVEL` and `GET_PLAYER_WANTED_LEVEL` rather than the older inferred raise/set command. The six old "armor" pools are correctly called body vitals: NativeDB identifies the matching per-ped vital getters/setter and the game's own restore-all sequence, but does not establish that they equip armor or represent vest durability. No vest grant is claimed. Refill all does health, stamina and readable body vitals; any later failure can leave earlier refills applied. Bulk capacity actions preflight every selected runtime pair and both existing saved values, never lower the higher paired rank for +10, then verify all selected runtime and saved values. They change capacities, not Fitness levels. Service vehicle issues the existing repair, cleaning and fuel requests for a single pinned current vehicle, with identity checks between writes. It can partially apply and does not claim health/fuel readback. The upright action requires a stopped (<=2 m/s), grounded vehicle, rejects boat/train models, preserves heading, and checks upright state; use only on road vehicles. Aircraft classification is not confirmed, so do not use it on aircraft.

Automatic assists are off on startup unless explicitly saved in the INI's [assists] profile. They use the existing native actions, not permanent cheats or global wanted caps. Periodic maintenance uses independent minimum intervals: health 500 ms, stamina/reserve ammo 750 ms, wanted 1.5 s, vehicle repair 2 s, body vitals 4 s, auto unlock/unalarm 250 ms and auto start engine 500 ms. The rotating cursor skips modes that are not due; due modes still share one native-work slot with at least 250 ms between completed work and the next start. Actual intervals can be longer with multiple assists or foreground jobs. When only slow modes are enabled, a living-player watchdog runs if no maintenance has checked the player for one second (outside foreground jobs). Missed periods are not replayed; jobs retain the existing 250 ms settling delay. Explicit enable actions still do their initial checks/refills, but an enable no longer resets the deadlines of unrelated modes. Passive menu sampling is deferred for a script update in which an assist or its watchdog did native work, not invalidated merely because of that work. These are fixed scheduling intervals; the assist profile controls which resource modes are selected, not native hashes. Health and stamina are read before refills, wanted is cleared only when nonzero, and reserve ammo is refilled only for a valid current owned firearm with readable ammo capacity and readback. The latter is reserve maintenance, not infinite clip or no reload. Body-vital maintenance uses the same range-checked and readback-checked restore action as the Player menu; an unavailable vital record stops that mode. Any failed mode stops; death, protagonist change, or a gap of more than five seconds in script updates clears all modes. They pause during other queued actions, teleport/cash jobs, and active inventory/vehicle-spawn jobs. No automatic application to a new character. Stop all from Player / Automatic assists. An explicit Stop all also clears the selected saved-assist preferences in memory (and writes them if auto sync is on); automatic safety stops do not clear them. The stop uses a separate local request rather than the native-action mailbox; it discards a queued assist toggle/enable without cancelling unrelated actions. It remains available during teleport, cash, inventory and spawn jobs, and without a valid player snapshot. The serialized dispatcher clears all assist modes on its next update, even if another job is pending; a native call already running may complete; a stop arriving during maintenance is processed immediately after that call returns to the dispatcher. Combined survival enabling also checks the stop request between each initial refill and before activating the modes. If script updates are paused the menu shows that stopping is pending until they resume. No further assist enable is accepted while stopping is pending. No persistent proof flags are changed. All additions require in-game validation; corroborated ABI and CI do not prove gameplay.

**Save toggles / Auto sync:** Player / Automatic assists / Assist preferences contains the five selected resource preferences (health, stamina, wanted, reserve ammo, body vitals), Apply preferences, Save toggles and Auto sync. A successful explicit live enable/disable updates the corresponding preference; combined survival enable selects the three corresponding modes. A failed live operation does not change it. A safety stop can show OFF / pref ON: the active mode has stopped but the preference remains selected. Each preference can now be edited directly, even without a loaded player; such edits update the selected profile, not the current game state, and suppress that mode in any pending restore. The normal live ammo toggle remains in Equipment. Save toggles saves selected choices, not a pending native request.

**Apply preferences:** explicitly reconcile the five resource modes for the confirmed current protagonist (including unsaved selections). Matching active modes keep their schedules, deselected resource modes stop locally, and missing selected modes are attempted once through the existing stable-player restore scheduler. The request binds the current player and preference mask; if the selection changes before dispatch it is rejected. Player loss or change, death, script stall or an explicit Stop all cancels remaining restoration. No retries or automatic rearm for a different protagonist. Applying an all-OFF profile stops these five modes; session-only vehicle assists are intentionally unaffected. Apply does not itself write the INI or change preferences. An already-running native may complete before a local edit or stop. Auto sync is off by default; enabling it saves the current preferences, and turning it off saves the setting as well. With sync on, later successful manual changes queue a write, coalescing any outstanding requests. Manual saves work without auto sync. Vehicle repair is bound to the current vehicle. All four vehicle assists are session-only and are not saved. Damage/tyre protection flags, Focus, no reload, buffs and one-shot actions are not restored.

```ini
[assists]
auto_sync = false
health = false
stamina = false
wanted = false
ammo = false
vitals = false
```

All keys default to false, including when a legacy INI lacks the section. On the first normal menu initialization (Insert), the saved resource modes are attempted once for a player observed stable for at least 600 ms, one mode at a time with the same minimum spacing budget as ordinary maintenance and the existing checks. Manual toggles suppress the pending restore of the corresponding mode; a stop, death, changed bound player or long script stall cancels the remaining restore. No retries on a failed mode and no automatic restart on a different character; use the explicit Apply preferences command after changing protagonist. An already-running native may complete before a stop. The UI thread updates only the managed INI keys beside dxgi.dll, preserving unrelated sections and comments, using a flushed temporary file and replacement; it checks for external changes before saving and refuses known conflicts. Invalid/unreadable INI recovery disables profile storage and automatic startup choices. The profile does not modify a game save. Restart after manual INI edits. The restore and persistence integration still needs gameplay testing.

### Checked vehicle maintenance and bulk ammo
Vehicle health is normalized on Scarlett 1.0.2.1. Repair invokes the fixed native, then restores any engine/body/tank health still below 0.99 to 1.0 and verifies the three getters. Auto repair only runs when damage is observed, for the vehicle pinned when enabled; exiting or changing vehicle, invalid readback, changing protagonist or stopping assists disables the mode. It is not an invincibility flag. Lock/unlock writes states 2/1 and verifies readback; tyre protection toggles the burst flag with readback, and is one-shot. It does not repair existing punctures. Fuel and cleaning still issue requests without corresponding verified readback. The bulk ammo action uses the 50 conventional firearm candidates from gta6master, checks runtime validity and ownership, and raises only the corresponding readable ammo types to their reported capacity. Shared ammo pools are merged using the highest reported maximum. It does not change equipped weapons, give missing weapons or grant arbitrary items. A failure during either bulk operation may leave earlier writes applied. See the [Scarlett NativeDB](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/nativedb/db/1794606036/natives.json) and [upstream validation trainer](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/samples/trainer/trainer.hpp) for ABI and in-game evidence; this Rust integration still requires gameplay testing. The collection native can replace existing inventory, and the async single-weapon/vehicle-spawn wrappers are blocked upstream after crashes, so those wrappers are not exposed here.

### Special ability test and equipment browser
Both the old assumed Focus setter (0x74C5D2DAF356C98E) and the one-shot VI_CHARGE_SPECIAL_ABILITY test (0x8C63A2329E25363C) have been removed from the executable action path. User gameplay testing did not confirm a Focus refill. The documented special ability amount getter returned 10.0 in an upstream test, not a normalized fraction. The optional Experiments / Special ability diagnostics page only samples enabled/active flags and raw amounts for slots 0 and 1 and exports them; `focus` defaults to false. No replacement setter, invented maximum, forced ability activation or automatic recharge. Saved Fitness Focus level and the 0–100 Focus capacity are separate, and neither is presented as an immediate HUD refill. The legacy Menyoo buff hashes are unnamed and have alternative interpretations in NativeDB, so no buff grant/removal is claimed. The standard ammo editor now groups the existing 50-key firearm catalog by live ammo-type hash (see Shared ammo types below). Individual firearm selection is retained only for the regular weapon catalog. All new in-game calls still need gameplay testing.

### Single-firearm acquisition and equip (default ON)
Back up the game save. The user reports single-firearm acquisition working (2026-12-02); this is not exhaustive validation. To enable it, set `weapon_acquisition = true` in `vc-menu-vi.ini` under `[features]`, then restart the host. Open Equipment / Weapons / Weapon catalog, select a catalog firearm, let ownership check automatically, then select Acquire and press Enter twice within the configured confirmation window (default five seconds), or once if `double_confirm_weapon = false`. The selection, protagonist and worker checks are performed again on the script dispatcher. No new weapon is equipped automatically. Equip selected firearm is a separate one-shot action for a valid owned firearm, checked using the current-weapon getter after the reviewed native call. The equip action remains unverified in this integration.
The request uses the upstream Scarlett 1.0.2.1 internal inventory transaction worker, not a guessed async script context or a collection that can replace the existing loadout. Three documented worker RVAs and a sentinel are restricted to the already pinned PE image and checked for function-entry/fingerprint consistency. The request layout is checked at compile time. Upstream static research and its C++ implementation are linked in THIRD_PARTY.md. This Rust path has **no SEH recovery** for an engine access violation and the inventory request can still crash or change a save unexpectedly. It submits one request and distinguishes the invalid transaction sentinel (rejected according to the pinned upstream static analysis) from a non-sentinel accepted ID. A rejection requires a two-second cooldown and a fresh automatic ownership check before manual retry. An accepted ID is polled for ownership at 100 ms intervals for up to eight seconds; a timeout, player change or failed readback requires a ten-second cooldown and automatic ownership check before other weapons can be acquired. Only the unresolved weapon/protagonist pair remains blocked; a fresh positive ownership readback clears that record. No automatic retry. Other queued native writes and assists pause while actively polling, not for the entire cooldown. An accepted transaction may still settle after timeout; a negative ownership readback is not proof of failure. No arbitrary item grants or bulk give-all. The road vehicle spawn worker is a separate configurable regular feature.

### Road vehicle spawn (user-tested, default ON)
Vehicle / Spawn vehicle is available by default unless an existing INI explicitly disables `vehicle_spawn`. It provides 178 candidate road vehicle presets in 12 categories (full 64-bit model keys), selectable 5–30 m distance, configurable explicit confirmation (double by default), Stop spawn / observation and Check last spawn. Stand still on foot on clear, level ground in offline free roam on a backup save. Catalog classes are upstream candidates, not a guarantee of build availability or safe placement. Boats, trains, aircraft and non-road categories are excluded from this initial browser. No automatic entry, old vehicle deletion, or modification of observed vehicles.
The exact-build gta6master research documents a 0xC0-byte request, create worker RVA 0x04ABE250, GUID conversion RVA 0x002A6520 and read-only pool pointer RVA 0x0ABBE8C8. Upstream notes user-confirmed spawn, and the user also reports the Rust integration working. This is limited gameplay confirmation, not exhaustive validation. There is no SEH recovery. The worker is prepared only when enabled; the script dispatcher requests model streaming, checks model validity, pins the player, snapshots the pool before one submission and observes new matching generation slots near the target. An accepted ID is not a completion receipt. Multiple matches are ambiguous; even a unique match is only an observation. No automatic retry. Documented rejected return/status pairs permit a manual retry after a two-second cooldown when model release succeeds. Accepted timeout or cancellation preserves a bounded read-only late-observation opportunity; unsafe states or ambiguous results still block spawning. A submitted task can still complete after observation stops. Model release is attempted and other native actions/assists are paused during the active job. Loading and accepted observation each have a separate 20-second deadline serviced on the script update, not while the game is paused.
Vehicle upright now passes the full-width model key into its boat/train checks. Saved teleport headings are validated in radians (±2π), not degrees; older files written by the trainer contain raw native headings, and manually edited invalid values are rejected without overwriting the file.

### Selected cash, shared ammo setter, seat access and clock
Cash now accepts multiples of $100 between $100 and $1,000,000 and retains the existing $100,000 batch limit, ownership/balance checks, and no retry on uncertain reward. It is not a direct balance edit. The current-weapon manual and automatic reserve refills share the validated ownership, ammo-type, capacity and SET_PED_AMMO_BY_TYPE path used by the catalog. Upstream reported the setter only raises reserve and caps at the inventory limit; no reload, clip write, arbitrary ammo or unowned weapon grant. A current-weapon change skips that refill; an unconfirmed increase to capacity stops the mode. The automatic mode ignores unarmed/melee/incompatible weapons. The full-reserve path now skips a redundant validity/ownership/type/capacity pass, using only the freshly read target, current reserve and final player/weapon checks. Any needed increase still uses the full revalidated write path; the ammo view also receives already-full readbacks without extending its sample lifetime. Seat moves are confined to the active current vehicle while stopped on the ground, using the full model key to check seat count and both seat-free and occupant checks before the tested SET_PED_INTO_VEHICLE native; the new seat occupant is read back. No NPC is ejected. This seat-switch use case is not yet live-tested in this trainer. World clock uses the existing verified time setter with explicit hour/minute bounds and immediate readback; the clock sample now refreshes once per second while World is visible; a chosen time remains a separate explicit draft. No weather or global time freeze added. Experimental INI flags now default on.


### Native weather controls

World / Weather provides one-shot sunny, overcast and fog presets and a separate clear-override action. The seven-cell setter `0x01F6A4A5A6E8B0E5` uses the documented argument form and the three distinct resolved hashes reported in the [upstream validation trainer](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/samples/trainer/trainer.hpp#L1572-L1588). See also the [native signature](https://gta6.gg/natives/0x01F6A4A5A6E8B0E5/). The 32-bit JOAAT request keys are different from the observed resolved weather hashes. The trainer checks the previous/next hash pair before and after each request; a matching hash is not proof of a visual transition or persistence. The sample refreshes every two seconds while Weather or Extra weather is visible and expires after five seconds. The menu names only the three confirmed resolved hashes; all other values remain hexadecimal. Optional read-only GET_RAIN_LEVEL (0x3ECFDDB46CE4A0B3), GET_WIND_SPEED (0xFBEEAF5B004818B1) and GET_SNOW_LEVEL (0xBE41E8F6E1A28D8F) each return one float cell. Values are shown raw without inferred units; a missing or invalid metric displays '?', and does not disable weather presets. Writes clear stale metrics until the next sample. Clearing the override calls both documented clear natives; the hash getters cannot verify that an override is gone. Weather actions require the corresponding resolved handlers and run on the script update thread. No continuous hold, rain/wind intensity edits, guessed RVAs or arbitrary weather hashes are included. Setting `[experiments] weather_extra = true` explicitly enables a separate test submenu with the THUNDERSTORM (0x7C1C4A13) and HURRICANE (0x320D0951) request keys from [ScriptHook VI's generated trainer data](https://github.com/modpapi/scripthook-vi/blob/78032d49a1e67941f370962707bb324670f82ca1/samples/trainer/trainer_data.inc). They have one and two upstream script references respectively, but no confirmed resolved hash or visual effect. These use the existing seven-cell setter once per activation, log before/after hashes and never claim a particular weather type was verified. The test submenu shows raw hashes and retains the clear-override action. Use outside missions; clearing an override may affect game scripts. This Rust integration has not been tested in gameplay.


### Runtime maximum health and basic vehicle controls

Player / Health / appearance samples the active protagonist's actual entity health and runtime maximum. Left/Right edits the proposed maximum in steps of 25, bounded to 100–1000; Enter on Apply sets that maximum (which can lower it) and refills to the selected value. A 30-second player-bound sample and an exact maximum readback before the write reject stale drafts; the maximum setter is followed by the entity maximum getter before the refill, then both are checked. The selected range is a trainer UI limit, not a claim about game limits. This is a runtime maximum, not the paired saved capacity ranks or Fitness progression. The game may reset it on character changes, missions or loading; persistent effects are unknown. The relevant Scarlett native signatures and the upstream test of the maximum setter/getter are documented in [NativeDB](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/nativedb/db/1794606036/natives.json). Clean and dry issues the documented blood, environment dirt and wetness clear requests for the active living ped. Visual confirmation is required.

Vehicle / Maintenance includes engine stop for the current driver of a grounded stopped vehicle, preserving normal auto-start, and close doors for the current stopped vehicle. Both require the documented Scarlett natives, pin the same player and vehicle, and issue one-shot requests; neither claims a verified engine/door state. Avoid mission vehicles. All actions run on the existing script dispatcher; no new RVAs, experimental config requirements or background overrides. This Rust integration has not been live-tested. Existing stamina refill retains its upstream fraction argument (1.0); the sources disagree about whether the argument is a fraction or an absolute amount, so no change is made without gameplay evidence.


### Shared ammo types

Equipment / Ammo types automatically scans up to four catalog entries per 100 ms while visible and no other job is active. It refreshes topology every 15 seconds and the distinct shared reserve amounts every second. It displays each distinct ammo-type hash found on owned, valid catalog firearms only once, regardless of weapon category. Known keys for pistol, revolver, SMG, shotgun, rifle, sniper and machine-gun ammo are identified using the factual [Scarlett upstream ammo-type list](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/samples/trainer/trainer_data.inc); unknown keys remain separate and are shown in hex. No assumptions that all guns in one category share ammo. The maximum for each pool is the highest readable capacity among its owned catalog members. Left/Right selects a pool and adjusts the minimum in steps of 50; Apply raises only to that floor, Max selected ammo type raises to the reported maximum. A draft belongs to the protagonist, ammo hash and sampled capacity; it expires with the 30-second sample. Before writing, the trainer rebuilds the owned catalog targets and rejects changed pool capacity or missing ownership. Current ammo is checked again and never intentionally lowered. A successful write updates the matching shared pool using verified readback; automatic sampling continues without discarding unchanged capacity drafts. Max all owned ammo types now reuses the full live catalog scan as the browser topology after successful writes and a final distinct-pool readback, instead of requiring a second catalog scan on opening Ammo types. Missing/failed readbacks still reject the action, and a failed bulk job can leave earlier writes applied. Manual refresh remains optional. Individual firearm selection is only in the weapon catalog. No new native hashes, RVAs, weapon grants or clip manipulation. The 50-candidate catalog is not exhaustive and pools without a readable owned firearm are not offered. This integration is not live-tested.


### Capacity drafts and saved-pair checks

Statistics and Capacity shortcuts automatically sample the live and saved capacity pairs on entry and every two seconds while either page is visible in the foreground. Health / appearance similarly samples current and maximum entity health every 500 ms. Manual refresh remains available; automatic reads leave unchanged draft baselines intact. These read-only jobs run on the serialized script dispatcher, pause during pending game jobs, expire their UI lease after one second, and discard results when the page or protagonist changes. Vehicle status and clock use one-second intervals; seat occupancy and weather use two-second intervals under the same lease. These additional reads are not automatic moves, time writes or weather overrides. Applying a custom time requires an explicit hour/minute edit based on a readable sample, rather than a default noon value; Noon and Midnight remain separate shortcuts. Cash balance refreshes every three seconds using the existing validated read-only internal workers; current position refreshes once per second using existing native getters. Automatic reads stop during active game jobs; the cash reward polling/confirmation path is separate. Fitness sampling remains manual. Each capacity row shows a single 0–100 value when the two live ranks and two save-stat values all agree; otherwise it shows live (`L`) and saved (`S`) values, collapsing identical pairs only. Missing saved pairs are shown as `S ?` and cannot be edited. All original baseline and readback checks remain intact. Left/Right drafts an absolute 0–100 rank; the Capacity shortcuts submenu selects a 1/5/10-point edit step (default 5), offers +10 and Max all and a manual refresh. Fitness is a separate optional submenu under Statistics. Enter on a capacity row applies that draft only; Apply all capacity drafts applies all selected rows in one checked request. Leaving Statistics or refreshing discards unapplied drafts. Drafts are tied to the active protagonist and the exact live/saved baseline and expire with the 30-second sample. All selected baselines are checked before the first write, checked again as each edit begins, and all four values per edited capacity are verified at the end. +10 uses the highest of both live and both saved values so it does not lower a higher saved value; bulk shortcuts require all four complete baselines. This is not atomic: if a native rejects a later write, previous writes may already have applied. Runtime/save readback is not proof of persistence after game reload. No new native hashes, RVAs, or experimental changes. Gameplay is not verified.


### Selectable vehicle seats

Vehicle / Vehicle access / protection / Vehicle seats replaces the two fixed driver/passenger shortcuts with a sampled selector for all reported seats (up to 64 including the driver). The model seat count and vehicle maximum passenger count must agree; the native index is -1 for driver and 0 onward for passengers. The active ped must actually be reported as a seat occupant, not merely associated with the vehicle. Seat occupancy refreshes every two seconds while Vehicle seats is visible. Left/Right or OK on Select seat explicitly selects a seat; the sample shows Free, Occupied, Unavailable or Current seat. A changed vehicle GUID, model, seat count or player origin seat, or a missing sample, cancels the selection. The menu presents a single coherent seat sample per paint; the exact selected layout and slot are carried through the queued action, not silently replaced by a newer sample. Move to selected free seat requires a fresh 30-second sample tied to the same player and vehicle GUID. It rescans the actual layout and occupancy, rejects changes in the original seat, checks stopped/grounded state and confirms the destination is still free immediately before SET_PED_INTO_VEHICLE; the destination occupant is checked after the call. Boats and trains are excluded; use only with road vehicles (aircraft classification remains unconfirmed). The model/passenger count agreement is a conservative compatibility check, not an assertion that every vehicle implements identical seating. No NPC is intentionally displaced and there is no automatic retry. A successful move attempts to refresh the sample. Native signatures for GET_VEHICLE_MAX_NUMBER_OF_PASSENGERS (0xEA19D1F9563AA0E3) and IS_MODEL_A_VEHICLE (0xD21824F5CAB09D98) are documented in Scarlett NativeDB. No new RVAs. This Rust integration is not yet gameplay-tested.


### Vehicle status and corrected damage-protection flags

Vehicle / Vehicle status samples the full-width model key (catalog name if recognized), engine/body/tank health, speed in km/h, door-lock state and the entity's damage permission. Health values are shown on the documented normalized scale; an unsupported component is shown as unavailable. Tank health is not fuel quantity. The snapshot refreshes once per second while Vehicle status is visible, follows the confirmed occupied vehicle, clears on an unavailable read and expires after five seconds. Manual refresh remains available. Manual vehicle mutations and actual automatic repairs invalidate the snapshot. Standard trainer vehicle actions and auto repair now require a living active protagonist and `IS_PED_IN_VEHICLE` (0xD86446245C11B5F8) to confirm the exact current vehicle with `atGetIn=false` rather than accepting `GET_VEHICLE_PED_IS_USING` alone. Its seven-cell Scarlett signature is corroborated by NativeDB; the exact false-flag combination still needs gameplay testing. Teleports and spawning retain their separate existing dispatch paths.

Player and vehicle protection toggles now use the matching `SET_ENTITY_CAN_BE_DAMAGED` (0x46F179E0F2F92ADD) and `GET_ENTITY_CAN_BE_DAMAGED` (0x0D0FFA028A20618C) pair. Upstream run 33 observed 1 -> 0 -> 1 with this pair; `SET_ENTITY_INVINCIBLE` modifies a different proof/flag and was not a reliable partner for this getter. The menu names the new action Damage protection, verifies the actual damage-permission flag, and does not promise immunity to every source of damage, mission failure or scripted death. These are one-shot changes, not continuously enforced; re-enable damage before changing characters or vehicles if needed. The previous invincibility setter is no longer issued; if it was used in an older build, restart/reload to clear any residual runtime proof state before testing. No new RVAs or experimental flags. Gameplay of this integration is unverified.


### Teleport near the other protagonist

Teleport / Teleport near other protagonist uses Scarlett's two-cell `VI_GET_SECONDARY_PLAYER_PED` (0xDA47D31E9BE29968) to find the other story character, independently of whether Jason or Lucia is active. The getter is documented in [Scarlett NativeDB](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/nativedb/db/1794606036/natives.json); the [upstream trainer](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/samples/trainer/trainer.hpp#L976-L990) notes that the secondary ped may be parked off-world. This implementation refuses unavailable, hidden, dead, airborne, in-water or non-on-foot companions, rejects extreme Z and invalid coordinates, and requires the active player to be on foot on dry ground. It never relocates the other protagonist. It targets a point three metres away on X, streams collision using the existing bounded teleport job, probes ground close to the companion's sampled elevation and requires the result within two metres vertically. Immediately before moving, it rechecks the companion GUID, proximity to the original sample, active player and offset. The normal previous-origin, cancellation and position verification paths apply. If the companion is moving or parked outside the world, the operation may refuse or time out without issuing a move. These conservative checks cannot prove a destination is obstacle-free or mission-safe; use in free roam only. No new RVAs, script patches or experimental flags. Gameplay of this integration is not yet verified.


### Consistent runtime health and teleport checks

Manual health refill, automatic health maintenance and the combined survival refill now share the same `GET_ENTITY_MAX_HEALTH` (0x92E8F3C3EA28A89F) path as the maximum-health editor. NativeDB's behavior analysis and in-game runs 5/32 support this getter and the entity health setter. Refills check the living protagonist and live maximum before writing, skip already-full/above-maximum health, and verify both current and maximum afterward. Verified normal health refills update the editor's sampled health without discarding a draft whose maximum-health baseline is unchanged; failed writes or readbacks clear that sample. Stamina refill now checks living player and finite, bounded current/maximum values before and after the existing setter; its disputed fractional/absolute argument is deliberately unchanged, with no automatic fallback write.

All teleport target selection, including saved-position sampling, now confirms a living protagonist and uses the exact `IS_PED_IN_VEHICLE` (0xD86446245C11B5F8) check for an associated vehicle. If no vehicle GUID is available, `IS_PED_IN_ANY_VEHICLE` (0xE2DA35F466854298, upstream probe flags false/false/true) rejects ambiguous entry/exit instead of moving a detached ped. During ground placement, three consecutive collision-ready samples must agree within a 0.5 m vertical span, including the first and last sample, before a single move is issued. Missing collision/ground evidence resets the sample window. The streaming timeout remains 12 seconds before placement; after the one move, position readback may settle for up to one second with the existing 5 m tolerance, and no move is retried. These checks do not prove that the ground is free of obstacles. The new occupancy checks and stability thresholds need live testing, especially boats and transitions. No new RVAs or experimental configuration.


### Live protection indicators

Player and Vehicle access / protection display ON/OFF for the corresponding sampled damage-permission flag and (for vehicles) tyre protection, plus the sampled lock state beside Lock/Unlock. `?` means unavailable, expired, a different protagonist or no confirmed current vehicle; it is not OFF. The visible page leases read-only sampling on the existing serialized script dispatcher, at most twice per second, with a one-second expiry. Sampling is suspended during queued operations, streaming, cash/inventory/spawn jobs ; closing the menu or changing pages removes interest. The flags are not continuously enforced, and the menu still performs the existing live toggle/readback when Enter is pressed. The tyre getter remains an inferred NativeDB name and needs live validation; other lock states are displayed numerically. A sample can lag a vehicle change by up to its refresh interval; it is not a guarantee of immunity. Nearby protection samples show lock state only, not nearby damage or tyre flags. No new native hashes, RVA, or config settings. Gameplay is not verified.


### Keyboard capture implementation

The process-lifetime proxy starts a dedicated low-level hook message-pump thread, following the [Microsoft LowLevelKeyboardProc contract](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc). It filters only the seven configured menu virtual keys for the exact eligible foreground host HWND, never records text or other key events, stores only bounded transient held/edge bits, and never invokes game natives, disk I/O or menu drawing from the callback. A press that began outside capture is not taken over while held; a captured release in the same foreground context remains paired even if the menu has since closed. Modifier combinations and injected events are passed through on initial down. The UI expires pending edges on foreground change and retains single-press confirmation. The hook is removed on normal message-thread shutdown. The default is capture enabled; `[menu]` / `capture_keys = false` restores old polling. This is not a game-wide input lock and is not yet verified in VIctory or other emulator input backends. No new game natives, RVAs or dependencies.


### Lock/unlock a nearby vehicle and all-buffs experiment

Vehicle / Vehicle access / protection keeps the current occupied vehicle as the first choice. If the protagonist is on foot, Lock/Unlock can select the closest matching vehicle within the configured radius (default 6 m), with an additional 2.5 m vertical-separation guard. The visible Vehicle access / protection page now previews a single confirmed current or nearby vehicle, showing its catalog model (or raw model key), distance when nearby, and sampled lock state. If none is confirmed, selecting Lock/Unlock reports the lookup reason instead of writing to an unseen target. The request binds the painted GUID and re-resolves it before writing. A lingering vehicle association after exit no longer blocks lookup if the explicit on-foot and not-in-any-vehicle (including entry transitions) checks agree. It checks the same GUID again before writing, rejects entry/exit transitions and validates the selected entity/range, then reads lock state 1 (unlocked) or 2 (locked) back from that same entity. No broad area unlock, automatic entry, or changes to occupant/owner state from the lock action. The Scarlett NativeDB documents GET_CLOSEST_VEHICLE (0xC9BAE7E4AD0BA2FC), a packed Vector3, radius, 64-bit model key, flags and a two-cell Vehicle result. After the user reported that the single flags-70 lookup failed, the shared lookup now checks the bounded candidate filters 70, 127 and 0 (model 0), rejects missing, stale, non-vehicle and out-of-range returns, and chooses the nearest valid returned GUID. These flags are drawn from the [GTA V native reference](https://github.com/citizenfx/natives/blob/master/VEHICLE/GetClosestVehicle.md), not verified VI semantics; they are not an exhaustive vehicle enumeration and may still miss vehicles. Following [ViceHook's nearby vehicle implementation](https://github.com/0x000NULL/vicehook/blob/cbc60af2ac621dd7adf8fbd06ede9f90908fb3d9/menu/menu.cpp), the lookup now uses GET_ENTITY_COORDS(entity, false) and a 50 m native search radius. Only candidates within the original configured action radius (2–12 m) and vertical guard can be acted on; the broader native search never expands the write radius. The preview distinguishes a vehicle outside that limit from no valid vehicle returned. The ambient vehicle-pool GUID conversion introduced in 58cd3e12 was removed after a reported crash when opening Vehicle; automatic lookup still uses only the earlier native. Spawn's separate, pre-existing observation path is unchanged. The user subsequently reported that automatic detection sees own/unlocked cars but misses locked ambient cars. A separate manual ray selection is available below; the automatic native filter remains unverified. The undocumented pointer-array ABI of GET_PED_NEARBY_VEHICLES is deliberately not called. Nearby selection is not gameplay-confirmed. If lookup handlers are missing, current-vehicle locking still works; disable the fallback in the INI if necessary.

**Explicit selection of locked/ambient cars (test):** In Vehicle / Vehicle access / protection, stand on foot facing the side of the intended car and choose Select vehicle in front (test). Unlike the closest-vehicle filter, this issues one short physical line-of-sight probe in the player's forward direction at a small height offset. It uses the documented Scarlett [SHAPETEST signatures](https://github.com/ragetools/vi-natives/tree/7ff7e0fe131ff87fedc069024ea58b18fb07161b/natives/SHAPETEST): START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE (0x5CE1AA79C886F927, eight input cells, one result) and GET_SHAPE_TEST_RESULT (0xAEF704E212175383, six input cells, one result). The latter takes aligned local BOOL/vector/vector/Entity output storage; the probe must return complete status 2 and a valid vehicle GUID. Trace flags 3 and options 7 are a cross-title hypothesis, and the final BOOL is false. These arguments and results are not yet gameplay-confirmed on Scarlett. The new ray is never called by menu opening, preview sampling or lock/unlock itself. The preview identifies the selected vehicle by model and distance, and existing lock/unlock revalidates the exact GUID and range before writing. The selection expires after 30 seconds; leaving the page clears it. A failed or expired manual selection refuses to substitute another nearby car: select again or Return to automatic vehicle lookup. Current occupied vehicle remains the first choice, and this explicit selection is for lock/unlock only (seat entry remains on its original path). No pool walk, new hook or internal conversion/RVA; no forced seat entry or changes to ownership. Select and confirm separately. Engine stop and close doors move into Maintenance to preserve the nine-row layout. Back up your save; if the ray does not detect a target, export diagnostics rather than repeatedly guessing or using unverified flags.

**Disable vehicle alarm:** Vehicle / Vehicle access / protection now includes a one-shot Disable vehicle alarm action for the exact current or previewed nearby vehicle, including an explicit ray-selected target. It uses SET_VEHICLE_ALARM (0xAF1B44ADE11A2AB3, Vehicle GUID + false) and IS_VEHICLE_ALARM_ACTIVATED (0xBADBA0A62170658B, Vehicle GUID), corroborated by [RAGE.Tools](https://github.com/ragetools/vi-natives/blob/7ff7e0fe131ff87fedc069024ea58b18fb07161b/natives/VEHICLE/SetVehicleAlarm.md) and the [ScriptHook VI PS5 native table](https://github.com/modpapi/scripthook-vi/blob/78032d49a1e67941f370962707bb324670f82ca1/platforms/ps5/runtime/natives_ps5.inc). Both handlers must resolve on the pinned build; the existing painted target and range/occupancy checks are applied before issuing the call. The action sends false even for an inactive alarm, then samples activation again. Readback proves only that the alarm is not currently active, not that it cannot rearm later. No guessed timer/horn native, global suppression, continuous calls, siren changes or police changes. The manual action is independent of the optional automatic entry assists described below. Gameplay effects are not yet tested. Vehicle status moves directly under Vehicle to retain the nine-row menu limit.

The optional Player buff actions port the three candidate Health/Stamina/Focus calls in [the earlier MIT Menyoo implementation](https://github.com/Nereziel/menyoo-dx12/blob/fc847b043d058524bc13d91156007bf759f44518/src/native_fitness.rs). They are distinct from meter refills and from Fitness levels. Scarlett NativeDB confirms the four input cells (Ped GUID, BOOL, BOOL) and void return, but the three names and effects are still unconfirmed. Apply uses (true, true), Remove uses (false, true), both as one serialized job with preflight of all three handlers and player checks before every call. No automatic reapplication, invented duration or guaranteed removal. Partial results may have applied if a later call fails. The UI reports calls issued, not verified buffs; inspect the HUD and export diagnostics from Experiments. Enable `buffs = true` only for testing on a backup save.


### Experiment defaults and equipment navigation
All five remaining experimental flags default to true in new or missing INI settings. Weapon acquisition is a regular feature. The retired fitness_native key is accepted but ignored. Existing explicit false values are preserved; update the existing INI if desired. Invalid configuration disables experiments. Opening the menu does not execute experimental writes. Weapon catalog and the no-reload test are grouped under Equipment / Weapons, not duplicated in Experiments. Entering acquisition checks only the selected entry; only a fresh not-owned entry can be confirmed. Successful acquisition immediately marks ownership and invalidates the separate ammo-pool snapshot. No bulk acquisition, new native hashes or real-world weapon functionality.


### Automatic weapon ownership and recovery

The user confirmed that single-weapon acquisition works. The browser now leases read-only sampling while the acquisition page is visible and the host foreground. It checks just the selected firearm using the existing validity, firearm and ownership natives at most twice per second. It automatically follows selection and protagonist changes, expires stale samples, and stops when the page is hidden or the UI stalls. No full catalog scan on opening, no full scan after every transaction, and no dependency on reserve-ammo getters. Successful acquisitions immediately show Owned when the same selection is still displayed; other selections are checked automatically. Reserve ammo and shared pools keep their separate snapshot and refresh when their page is opened. The full catalog refresh remains optional.

A rejected transaction may be tried manually after a two-second cooldown and a successful automatic ownership check. An accepted but unconfirmed request blocks only the same firearm/protagonist pair after a ten-second cooldown and fresh ownership check; other valid entries can be acquired. A late positive ownership result clears that pair; absence is not a transaction failure receipt. No automatic acquisition, retry, equip, new native or extra hook. The configurable confirmation (two presses by default) and live pre-submit validity, exact player, inventory identity and ownership checks remain. The automatic browser is not yet gameplay-tested.


### Weapon catalog and live shared-ammo sampling
Weapon acquisition has been promoted following user gameplay confirmation; legacy INI keys still work and duplicate aliases are rejected. The catalog remains available to equip owned weapons when acquisition is disabled. A separate explicit Equip action uses the eight-cell Scarlett ABI (SET_CURRENT_PED_WEAPON, hash 0xAB6883F352096D4D) and the reviewed upstream sample arguments true, 0, false, false, 4. Live validity, ownership, player identity and current-weapon readback are checked; a failed readback is not reported as success. No auto-equipping, auto-acquisition, or automatic retries. Ammo sampling runs on the existing serialized script dispatcher only with the Ammo types page visible, using a one-second UI lease. Topology is scanned in bounded four-entry chunks and reserve amounts are read once per unique ammo hash. Successive verified writes update the amount without invalidating the entire ownership topology. Inventory changes invalidate the topology and trigger a new scan. Stale data is rejected and all writes recheck the live capacity. These new paths need gameplay validation.


### Automatic unlock on actual entry attempt (test)

Vehicle / Automatic assists / Auto unlock on entry is an optional session-only toggle, off by default. It runs inside the existing protagonist-bound assist scheduler (250 ms minimum interval and shared native-work budget) and respects nearby_vehicle_lock and nearby_vehicle_radius_m. It waits for the corroborated IS_PED_TRYING_TO_ENTER_A_LOCKED_VEHICLE (0x201A0973BB2D72A2, Ped GUID -> BOOL) and resolves the actual entry-task vehicle with GET_VEHICLE_PED_IS_ENTERING (0x27C85A0306D96E51, Ped GUID + false -> Vehicle GUID). Both signatures are documented by [RAGE.Tools](https://github.com/ragetools/vi-natives/blob/7ff7e0fe131ff87fedc069024ea58b18fb07161b/natives/PED/IsPedTryingToEnterALockedVehicle.md) and corroborated by the ScriptHook VI PS5 native table. The meaning of the second getter argument remains provisional; the false variant must be gameplay-tested. No lock write occurs on enabling the toggle or when no real entry attempt exists. Only the exact existing in-range vehicle from that task is eligible; occupancy, player, entry task and GUID are rechecked before a single state-1 write, then the lock readback is verified. One write at most per observed attempt/GUID; a missing target is logged once rather than substituted with a different car. A new attempt can retry. No automatic raycast, pool scan, extra hook, forced entry or task cancellation. Alarm suppression is a separate switch. The manual ray selection was reported working for locked cars; the new automatic task-based lookup is not yet gameplay-confirmed. If a normal entry attempt is missed, a different getter flag may need independent validation; use manual ray selection and export diagnostics. Actual polling can be slower with other assists or foreground jobs. Auto unlock stops with Stop all, player loss/change, death, script stall or native failure, and is excluded from saved assist preferences. Auto repair is now grouped with the other vehicle assists under Vehicle / Automatic assists.

### Independent auto unalarm and auto start engine (test)

Vehicle / Automatic assists groups Auto unlock on entry, Auto unalarm, Auto start engine and Auto repair current vehicle. The switches are independent, off by default and session-only. The runtime scheduler uses a 16-bit mask for nine modes; the persisted five-resource INI profile and its bit mapping are unchanged. Stop all still clears every active mode. No new input hook or polling thread.

- **Auto unalarm** acts on the real entry-task vehicle (locked or normal entry), or the currently occupied vehicle, using the existing SET_VEHICLE_ALARM(false) and activation getter. It additionally uses the corroborated IS_PED_GETTING_INTO_A_VEHICLE (0xA8DDB87144F9D4D4). It checks the same GUID again before disarming, does not pick arbitrary nearby vehicles, and does not repeat the write for the same continuously observed target. When both auto unlock and auto unalarm are enabled, the scheduler gives the alarm step a chance before the unlock step in the same bounded work slot, with independent error handling. A transition that happens between samples can still allow a brief alarm. An inactive readback does not establish permanent disarming; rearming by the game is possible. The manual Disable vehicle alarm action remains independent.
- **Auto start engine** detects a new confirmed driver-seat vehicle (including a change from passenger to driver), checks GET_IS_VEHICLE_ENGINE_RUNNING (0xD33613CFE552CF8A, [RAGE.Tools](https://github.com/ragetools/vi-natives/blob/7ff7e0fe131ff87fedc069024ea58b18fb07161b/natives/VEHICLE/GetIsVehicleEngineRunning.md)), and uses the existing SET_VEHICLE_ENGINE_ON(true,true,false) request only when not running. The current driver vehicle is seeded when enabling the switch, so it will not restart an engine already deliberately stopped. No repeated start, forced-on flag, start while passenger, or promise of instant readback; actual engine starts can settle later. The same driver vehicle must still be confirmed before and after the request. Exit/seat change resets the observed driver binding.

Both use the existing bounded assist dispatcher and stop on native failures, player changes or Stop all. The new automation is not yet gameplay-confirmed; manual engine and alarm controls are unchanged. Use a backup save and avoid scripted mission vehicles.

### Enter a nearby vehicle using the seat selector

Vehicle / Vehicle access / protection / Vehicle seats now samples the occupied vehicle first. On foot, when `nearby_vehicle_entry = true`, it uses the existing nearest-vehicle native and `nearby_vehicle_radius_m` (default 6 m). The displayed name and ten-second nearby sample identify the selected road catalog model; Left/Right selects a seat. Enter selected nearby seat explicitly places the active protagonist in the selected free seat with SET_PED_INTO_VEHICLE, rather than playing a normal entry animation. It refuses ambiguous player transitions, unknown road models, changed nearest GUID/layout, moving or airborne vehicles, and occupied/unavailable seats. It repeats selection and checks occupancy immediately before the call, then verifies the current vehicle and selected seat occupant. It does not change door locks, displace NPCs, automatically enter or retry. The native may have its own lock behavior. Current-vehicle switching is unchanged and remains available if nearby entry is disabled or its lookup handlers are missing. The existing nearest-vehicle filter is provisional, and this new integration has not been gameplay-tested. No new native hashes, RVAs, or hooks.


### Spawn recovery without needless restart

The [pinned Scarlett spawn analysis](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/analysis/vehicle-spawn-scarlett.md) documents statuses 1–4 with invalid ID as rejected and status 5 with a valid ID as accepted. A rejected request no longer permanently locks spawning: after successful model release and a two-second cooldown, confirm a new request manually. Unknown or contradictory results still fail closed. Model loading and accepted-result observation each have their own 20-second window. If an accepted request times out or the user stops observation, Check last spawn reuses the exact pre-submit pool snapshot within 60 seconds of acceptance, with the original player and within 50 m of the target. It makes no new model request or create call. A unique new matching vehicle permits subsequent requests, but is not an exact completion receipt; zero matches leave the accepted request unresolved. Pool changes, ambiguity, worker inconsistency, expired observation or unconfirmed model release retain the conservative restart requirement. There is no auto-retry, auto-entry or deletion based on the observed vehicle. The new recovery behavior is not yet gameplay-verified.

### Additional upstream research reference

[VIper](https://github.com/viper-community/viper/tree/e05638128b3624caecafd74a8b3d2145ba6bb59a) documents a Rust framework for the same Scarlett build, including checked game addresses, entity queries, vehicle operations and Scaleform menus. It is GPL-3.0-or-later; its implementation is not incorporated into this MIT trainer. Treat its factual native/ABI observations as candidates for independent corroboration, not proof of compatibility with this dispatcher.
