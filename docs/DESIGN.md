# Native-first trainer: architecture and scope

## Source review (2026-12-02)

| Project / revision | Relevant evidence | Decision |
| --- | --- | --- |
| [joeplenty/menyoo-dx12](https://github.com/joeplenty/menyoo-dx12/tree/e2a53fc91dcd564bc3cfa306a40e02a9911bfc34), MIT | Rust DXGI forwarding, factory/swapchain hooks and DX12 rendering | Keep the small proxy and later port only an isolated renderer if useful. No giant RVA table, PostFX or Spooner. |
| [oakboat/gta6master](https://github.com/oakboat/gta6master/tree/fe12580e0ed285da5dd3802a731852c97c49ee38), MIT | `src/native_invoker.cpp` PE exception table scanning; `game_features.cpp`, `trainer_features.cpp`, `player_progress.cpp`, `vehicle_spawn.cpp` | Main reference for Scarlett handler discovery, script update dispatch and selected feature ABI. Do not copy direct-RVA transactions or external loader by default. |
| [modpapi/scripthook-vi](https://github.com/modpapi/scripthook-vi/tree/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6), license not declared in repository metadata | `src/core/native_context.h` distinguishes Xbox's 24-byte call context from old RAGE; `sdk/include/shvi/natives_vi.hpp` documents two-cell GUID and vector representations; table parser verifies IDs | Consult ABI and research; no imported source without license review. No external ScriptHook dependency. |
| [jamubc/NativeTrainerVI](https://github.com/jamubc/NativeTrainerVI/tree/f6bc4eb1854efd4f34def1863fdeeffc57b86add), MIT | Lua menu capability and section patterns; README explicitly says most game functions are placeholders | Menu inspiration only, not a working backend. |
| [jamubc/ScriptHookVI](https://github.com/jamubc/ScriptHookVI/tree/1b7dff62b83d1d323c6012196385eb2d56ac02de), MIT | Rust host, Lua scripts, generic call bridge and overlay | No Lua/raw call bridge, arbitrary memory editor or injection loader in this trainer. |
| [Keel62155/VIctoryTrainer](https://github.com/Keel62155/VIctoryTrainer/tree/2ac3bbc8286393259437d117617ec0fc9493f595), GPL-3.0 | ScriptHook VI host and vehicle trainer edits | Feature reference only; do not copy GPL code into MIT project. |
| [fraustiz/fro-trainer](https://github.com/fraustiz/fro-trainer/tree/a487b669a4fae5b52deefb016285892a10bf2783), repository metadata MIT | ScriptHook fork, vehicle research and model catalog | Consult vehicle research; audit individual file licenses before reuse. |
| [OnlyMoisties/gta6-native-invoker](https://github.com/OnlyMoisties/gta6-native-invoker/tree/38dcdea443f6e54bbaaa41aa53a7e64845c07489), no declared license | PS5 invoker and native table | PS5 is useful for hash/signature hypotheses only; never assume its handler RVAs or native ABI apply to Scarlett. |
| [71s95/GTA6-TrainerBase](https://github.com/71s95/GTA6-TrainerBase), [IlDraco/GTA-VI-Trainer-Il_Draco](https://github.com/IlDraco/GTA-VI-Trainer-Il_Draco) | README-only repositories at review time | Not viable foundations. |

No live verification of other trainers was performed. Individual handler names,
guessed signatures and advertised features are not proof of working gameplay.

## Architecture decision

One Rust x64 DLL named `dxgi.dll` beside the DXGI-loading executable.
The system DXGI module and its original ABI are preserved. No game code in
DllMain, no launcher, no runtime dependency on ScriptHook, no mandatory config. An optional INI controls visibility and authorization for each experimental group.
Insert toggles the menu. Start with a compact nonactivating Win32 menu;
move to an in-swapchain DX12 UI only after validating the native runtime.

Native handler lookup: validate exact supported Scarlett PE build, enumerate
.pdata runtime functions, extract hash from wrapper branch, reject ambiguous
matches, cache by hash. Verify executable page and handler fingerprint before
dispatch. This removes per-native address configuration, not build-specific
reverse engineering. Native VM context is 24 bytes on Scarlett: arg pointer,
result pointer, argument cell count, return cell count. GUID and packed vector
values occupy two 64-bit cells; bool and float one. Keep signatures in typed
feature modules. No unrestricted user-supplied native calls.

Only the validated script UpdateAll callback may invoke natives. Actions
capture the current Story Mode player, have bounded lifetime and revalidate
identity. A streaming job advances on later ticks, never blocks the script
thread or reinterprets an engine pointer as a GUID. Distinguish handler
available, request issued, verified by readback and experimental.

## Prioritized small menu

1. Player — replenish health/stamina/focus, equipped armor; wanted level;
   god mode, never wanted, unlimited stamina after original-state restoration
   and character-switch behavior are validated.
2. Statistics — active protagonist; current/paired capacity ranks, incremental
   or maximum values with save-stat readback, read-only fitness levels.
   Strength/cardio/focus levels, buffs and cash after ABI/transaction validation.
   Do not conflate capacity ranks (0–100) and actual fitness level.
3. Vehicle — repair, clean, engine, fuel, protection, upright; curated spawn
   list only after model streaming and spawn completion are verified.
4. Teleport — waypoint, forward, save/return position. Prefer native
   collision request + verified ground, timeout, same current vehicle/ped,
   cleanup on completion/cancellation; never move to guessed ground.
5. Equipment / Weapons — refill ammo and equipped armor, inventory-based
   weapon/equipment acquisition and equip only when confirmed; no raw writes
   to inventory. Unknown async acquisition signatures remain unavailable.
6. World — optional time shortcuts only.

Avoid model editor, free camera, NPC spawner, graphical effects, arbitrary
memory tools, broad world manipulation and large generated menus. Only expose
a small actionable subset; show unavailable if prerequisites fail.

## Validation

Windows CI compiles tests, builds the single release DLL, checks 19 DXGI
exports and verifies system factory forwarding with menu disabled. This is
not a live gameplay test. No build is considered usable until compile/tests
succeed. Test in offline free roam on a backup save; verify one action at a
time, including switching protagonists, entering/exiting a vehicle, expiry
while paused, and unsupported builds. Preserve process-lifetime hooks and
original trampolines. No online-mode or anti-cheat bypass support.

## Implemented after review

Menu categories, Insert, active-player capacity drafts, one-shot damage-flag toggles, fuel and native collision-streamed teleports are implemented on the feature branch. Weapon acquisition and vehicle spawning remain deferred: the examined trainers often use build-specific inventory transactions, model-pool operations or async script task APIs. These should not be replaced by invented synchronous native signatures. No complete source import from the reviewed trainers was made.

## Cash transaction exception

The user requested the proven Menyoo cash transaction path in the small trainer. `cash.rs` isolates the known-build inventory getter, balance getter and game-owned reward submit worker, using the MIT research from Menyoo and gta6master. This is intentionally not a guessed native hash or a general RVA editor. Preserve one in-flight job, exact readback, identity checks, bounded amounts and no automatic retries. Optional initialization refuses incompatible mappings while leaving native-only functions available. The Cash Transaction submenu is under Statistics. Direct cash writes remain excluded.

## Fitness editor scope

A separate Fitness submenu provides per-attribute editable saved levels and Max all Fitness, using the existing native integer stat ABI. Independent Save Garage research (NotHGM/save-garage, c68c09eb, engine/levels.py) corroborates the ranges and the separate ScriptCharacterPhysique record. Only factual layout/behavior observations were consulted; no GPL source was copied. The currentlevel setters are experimental and verify only immediate saved-stat readback. Live progression and the secondary record require additional verified Xbox-build research; saved-only writes may be overwritten. No rank or cosmetic physique value is presented as Strength/Cardio/Focus level. The user can set a draft with Left/Right, apply with Enter, or maximize all three after reading them; failed reads disable the affected edits.

## Isolated experiments

## Basic gameplay additions

The regular menu prioritizes health/stamina/vitals, wanted, capacities, maintenance, reserve-ammo refill and vehicle recovery. Normal weapon reload is omitted. The [ScriptHook VI NativeDB](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/nativedb/db/1794606036/natives.json) corroborates the clear/get wanted pair, rotation and speed helpers, weapon/ammo getters and refill. Its descriptive vital names correct the earlier armor label. A small optional native-only resource scheduler is target-bound, disabled by default, bounded and suspended during other work. The standard menu does not modify infinite clip flags or global wanted caps. An explicit one-shot infinite clip ON/OFF test is isolated under Experiments, without state claims or automatic reapplication. Service vehicle pins one vehicle across repair, clean and fuel requests; body-vital auto maintenance shares the existing checked restore routine. Weapon acquisition and spawning are not imported just because a catalog exists; the reviewed worker/async ABIs are not yet gameplay-confirmed. Fitness experiments stay isolated.


### Location slots and checked resource shortcuts
Four in-memory saved locations per protagonist and a previous-origin slot reuse the existing streaming job. Manual X/Y ground teleport takes an integer coordinate draft initialized from a script-thread sample, with selectable bounded steps; no arbitrary altitude or new native ABI. Save/clear are local state operations. The previous origin is recorded only after the move call returns, with actual departure position sampled immediately before the move. Manual reserve refill now shares the existing ammo checks and distinguishes no weapon, full capacity and partial progress. The survival assist shortcut verifies all three resource operations before enabling their scheduler bits, without changing wanted/ammo choices or granting unverified buffs.

### Vehicle health and owned reserve maintenance
The checked repair path uses engine/body/tank getters with the observed Scarlett normalized 0–1 scale, not a GTA V 1000-point scale. Auto repair is a resource-scheduler mode pinned to the current vehicle GUID, and never reapplies to a replacement vehicle. The protection submenu exposes readback-checked lock states and the tyre burst flag. Equipment max reserve iterates a bounded 50-key conventional-firearm catalog, validates each candidate in the running build, checks current protagonist ownership and uses the reported maximum for each distinct readable ammo type. The upstream tested ammo setter uses a zero final argument. No persistent weapon grant is assumed; the collection native replaces existing weapons and upstream blocks the uncertain async weapon/vehicle creation paths. No new internal worker or fixed RVA introduced.

The old unnamed normalized Focus setter is removed: NativeDB identifies a different charge handler with script-observed arguments and an amount getter with unknown units. Only enabled, inactive ability slots receive a one-shot test; raw before/after values are logged. No guessed legacy buff semantics or weapon grant worker. The owned firearm browser filters the existing catalog by category and exposes a checked per-selection reserve refill.

The UI thread owns a versioned location file; script actions only mutate mutex-protected in-memory slots and increment a revision. Flush snapshots the slot array without holding the mutex during disk I/O, checks the baseline file, then writes a same-directory temporary file and renames it. Invalid, oversized or externally changed files detected before a write are not overwritten. There is no multi-instance writer lock. The previous origin remains transient.

### Opt-in inventory acquisition test
The native-first dispatcher has one more isolated exact-build exception: the documented gta6master inventory transaction worker. Default-off INI opt-in and double confirmation gate a single catalog firearm, with current-protagonist and stable inventory identity checks, preflight and reviewed request layout. No arbitrary item or collection grant. No retries; ownership readback is bounded and uncertainty locks further requests for the session. While pending it participates in the same foreground exclusion as cash and teleport. The Rust worker does not recover SEH faults; executable/fingerprint checks and static reverse engineering do not prove gameplay or save safety.

### Optional experiment settings
After the first successful DXGI factory call, the proxy loads or creates the default INI beside the actual loaded DLL, before starting the UI or keyboard hook. The settings are immutable for the host lifetime, without a reload path that could change active bindings. The [menu] section controls trainer startup, input capture and directional repeat; [keys] maps the seven distinct menu intents to an allowlist of virtual keys, with Insert as the default toggle. Both the hook and polling use the same validated mapping. A malformed, oversized or unreadable file disables capture, optional features and all experiments and falls back to default polling keys; no existing file is rewritten. The root omits Experiments unless any flag is enabled; subpages/actions are filtered independently. The same action authorization is checked at mailbox submission and at execution. The inventory worker is not prepared unless its own flag is enabled. Diagnostics export alone can be enabled without authorizing any write. The template is shipped in CI artifacts; no new native or RVA is introduced by this change.

### Road vehicle spawn and forward teleport
Following user gameplay confirmation on 2026-12-02, these two actions are regular menu features, with separate `[features]` switches defaulting to true. Legacy keys in `[experiments]` preserve their explicit values and are rejected if also defined in `[features]`. The UI hides disabled features, the dispatcher still enforces the configuration, and the existing backend checks are unchanged. Vehicle / Spawn vehicle and Teleport / Forward 5 m do not trigger the Experiments root; individual repair/clean/fuel actions move into Vehicle / Maintenance to keep the nine-row layout. This is limited user testing, not a guarantee of all catalog entries or destinations.
The road catalog uses the upstream exact-build 0xC0 vehicle request with inline mods and zero callbacks, one bounded streaming/submission job, read-only pool generations, type/model checks and nearby GUID/position observations. No game-memory writes outside the game-owned request; no guessed synchronous native, automatic seating or deletion. Documented rejection pairs now allow a manual retry after a cooldown; an accepted timeout or cancellation retains a bounded opportunity for late read-only observation. Unsafe or unresolved states still block further submissions. Cancel only stops local observation/releases the model request, not the accepted game task. No SEH recovery or claimed exact request-to-entity attribution. The original model key is 64-bit and heading is in radians; these facts also correct vehicle upright's model checks and teleport heading validation. Experiments are available by default and can be disabled in INI.

### Basic action refinements
Selected cash amounts are bounded multiples of $100 and use the unchanged reward batching and readback path. All owned firearm reserve refills share the checked ammo-type setter; current weapon selection is rechecked and no write occurs above reported capacity. Seat switching uses the existing active vehicle identity, full-width model seat count, free/occupancy checks, stopped-ground guard and occupant readback, not a nearest-vehicle or NPC-ejection shortcut. The World clock selector reuses the established native ABI with hour/minute bounds and readback. No additional internal addresses or enabled experiments.


### Nearby vehicle lock and optional combined buffs
Lock/Unlock prefers a confirmed current vehicle; otherwise an INI-configurable on-foot nearest-vehicle fallback uses the corroborated Scarlett native signature and a provisional GTA V road filter. The query runs only for an explicit action, with same-target pre-write re-selection, entity/3D range and transition checks, and exact GUID lock-state readback. A missing optional lookup does not disable current-vehicle lock. No pool traversal or new RVAs. Buffs are three candidate native calls ported from the earlier MIT project, gated independently by `[experiments] buffs`, exposed in Health / appearance only when enabled. Preflight all handlers, check living protagonist before each call, and log partial dispatch; no readback or claim of established effects. No action runs automatically.


### Inventory acquisition recovery
The upstream invalid sentinel is treated as rejected, distinct from an accepted transaction without positive ownership. Rejection starts a short cooldown; unconfirmed accepted requests are recorded by protagonist and catalog weapon and start a longer cooldown. A successful explicit catalog refresh after the cooldown permits new requests for other weapons and reconciles late positive ownership. It never interprets absence as proof of terminal failure. A still-unconfirmed pair is not reissued; switching protagonists does not erase it. No session-wide permanent block for ordinary rejected or timed-out requests, no automatic retry, no new worker or guessed status ABI. Internal invariant failure or invalid worker fingerprints still fail closed.

The keyboard event word now uses a conditional compare-exchange loop with the same acquire/release ordering, retaining the declared Rust 1.88 minimum rather than requiring the renamed atomic update API.


### Focus shortcut
Player / Refill Focus (test) is the existing gated special-ability charge action, now exposed alongside the other refills. The separate diagnostic page retains the raw before/after slots and export; the individual body-vitals refill moves into Health / appearance to maintain the nine-row layout. The charge uses only observed script arguments and refuses active or disabled abilities. Report observed increases, partial changes, unchanged amounts or decreases without assuming a known maximum. No additional unverified native or auto-charge is introduced.


### Fitness native capture removal
Following a reported system crash on 2026-12-02, the runtime Fitness native detour, capture ring, original-trampoline replay, delayed replay readback and UI actions are removed. A retired INI key is parsed as a boolean for backward compatibility but is not part of runtime settings. The existing saved-stat editor remains independently gated. Ordinary bounded diagnostics still export event messages; no additional native hook is installed. The OS-level crash cause is unknown, and the remaining trainer paths still require gameplay validation.


### Automatic selected-weapon browser
The acquisition page publishes a one-second lease keyed by exact Player and catalog index; a separate two-second sample is refreshed at most every 500 ms on the serialized script dispatcher, only with the page visible and no foreground job. Generation checking discards results from prior selections. The sample covers validity and ownership only and is independent of reserve-ammo invalidation. The live acquisition path retains exact player/worker/ownership checks and no longer requires a full catalog snapshot. Success marks the selected owned entry and invalidates the ammo snapshot without a full scan. Cooldowns recover on fresh ownership reads; unresolved accepted transactions are reconciled only on positive ownership. No automatic grant or retry. Optional full catalog refresh remains a manual fallback.


### Standard weapon catalog and incremental ammo views
User-tested acquisition moves from experimental authorization to the regular feature switch; its legacy config key remains an alias. Catalog ownership sampling is independent of the worker switch, enabling owned-weapon equip even when acquisition is off. Equip uses the reviewed eight-cell Scarlett native and original upstream arguments, exact player/validity/ownership guards and current-weapon readback. The existing acquisition confirmation and recovery are unchanged. Ammo topology sampling is leased to the visible page and processes at most four entries per 100 ms, with a 15-second rescan interval. Distinct reserve amounts refresh every second; verified writes update matching cached entries. Player, lease generation and sample expiration prevent stale publication. No extra hook, automatic inventory grant or new worker addresses.


### Nearby seat entry
The seat selector distinguishes a confirmed current-seat sample from a nearby vehicle sample with no current seat. On-foot entry is a separate INI-gated action with a ten-second sample lifetime, using the existing nearest-vehicle lookup independently of the lock feature. Only known road catalog models are accepted in the new path. Exact player, same nearest GUID, layout, stopped/grounded state, and free-seat checks precede the existing SET_PED_INTO_VEHICLE native; current vehicle and destination occupant must agree afterward. No new hook or automatic entry. Existing current-seat moves require no nearby natives. The provisional lookup filter and new path require live testing.


### Spawn submission and observation recovery
Classify only status 1–4 with the invalid ID as rejection, status 5 with a valid ID as acceptance, and all other combinations as unknown. Rejection plus successful model release starts a two-second cooldown; no submission is repeated automatically. Model loading and accepted observation use separate timeouts. Accepted timeout/cancellation retains one bounded pre-submit pool snapshot for explicit late checking, limited to 60 seconds from acceptance, exact original player and proximity. A unique matching entity permits further spawns under the same observational semantics as normal success. Missing, ambiguous or stale evidence is not treated as a definitive failed task; unknown result, worker/pool inconsistency and failed model release retain fail-closed behavior. No new native hashes, callbacks, RVAs, or deletion.


### Confirmation policy and foreground mouse guard
The startup INI controls independent double-confirm switches for weapon acquisition and vehicle creation, plus a bounded shared timeout. The default retains two distinct activations. One UI confirmation gate binds the full Player identity and Action (including vehicle model index and distance) and consumes it on submit. Selection changes, disabled rows, expiration, player changes, navigation and foreground/menu transitions clear the gate. The window procedure validates the foreground host against the UI thread's last visible host before accepting a mouse click; a changed player/page cancels the click rather than applying the old row. The keyboard path rechecks foreground immediately before confirmation. No changes to native ABI, backend authorization, job serialization, transaction retry behavior or hooks. These controls are not yet gameplay-tested.
