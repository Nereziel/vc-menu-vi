# Sources and attribution

This project is distributed under MIT. The small Rust implementation draws on:

- [oakboat/gta6master](https://github.com/oakboat/gta6master/tree/c274e4d0ee0753a1a52e620675276633a5c7c5b8):
  PE exception-directory hash extraction, Scarlett image identity,
  script UpdateAll signature and individual action/native ABI research.
  See [license](licenses/gta6master-MIT.txt).
- Original [joeplenty/menyoo-dx12](https://github.com/joeplenty/menyoo-dx12/tree/e2a53fc91dcd564bc3cfa306a40e02a9911bfc34) (MIT): DXGI forwarding and drop-in DX12 trainer architecture; copyright (c) 2026 joeplenty. The fork used below preserves the original license.
- [Nereziel/menyoo-dx12](https://github.com/Nereziel/menyoo-dx12/tree/fc847b043d058524bc13d91156007bf759f44518):
  System32 DXGI forwarding design, native context return counts, story
  protagonist checks and meter readback logic. Menyoo source repository
  contains an MIT LICENSE; no wholesale Menyoo crate or graphical assets
  are included here. See [license](licenses/menyoo-MIT.txt).
- MinHook through the Rust minhook crate; Windows bindings via windows-sys.
  Dependencies retain their original licenses.

No upstream game's binaries, assets, dump or complete native database is
distributed. Individual native hashes are used to identify handlers, not
hardcoded per-function RVAs.

The Cash Transaction backend uses the documented reward-request ABI and worker addresses from `oakboat/gta6master/src/player_progress.cpp` and the earlier Rust port in `Nereziel/menyoo-dx12/src/native_fitness.rs`, at the pinned revisions above. The original MIT copyright notices are retained.

Fitness range and duplicate-record behavior reference: [NotHGM/save-garage](https://github.com/NotHGM/save-garage/blob/c68c09eb40224b5f3267891cbacb59bb54771111/engine/levels.py), GPL-3.0 with repository notices. Consulted factual save research only; no Save Garage source is included or ported.

- [oakboat/gta6master weapon catalog](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/src/weapon_catalog.inc) (MIT): conventional firearm keys and names, derived from the upstream candidate list. Existing license notice is retained.
- [modpapi/scripthook-vi Scarlett NativeDB](https://github.com/modpapi/scripthook-vi/blob/505c54aa90cecba32b4bcf3b325e5c89a20ca0d6/nativedb/db/1794606036/natives.json) and its validation trainer: factual native signatures, vehicle health scale, lock states and ammo setter call convention; no trainer source copied.

- [oakboat/gta6master Scarlett weapon acquisition analysis](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/analysis/weapon-acquisition-scarlett.md) and [implementation](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/src/game_features.cpp) (MIT): exact-build inventory worker call and 0x90-byte request layout, adapted into the opt-in Rust acquisition test. Existing gta6master MIT notice is retained.

- [oakboat/gta6master Scarlett vehicle spawn analysis](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/analysis/vehicle-spawn-scarlett.md), [implementation](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/src/vehicle_spawn.cpp) and [vehicle catalog](https://github.com/oakboat/gta6master/blob/fe12580e0ed285da5dd3802a731852c97c49ee38/src/vehicle_catalog.inc) (MIT): reviewed request/pool layout, worker addresses, model streaming and road catalog subset. Existing upstream MIT notice retained.


- The optional all-buffs action ports the three candidate calls and argument tuple from the pinned MIT Menyoo `src/native_fitness.rs` listed above, cross-checked against the Scarlett NativeDB cell counts. Their effects are not independently established. The nearby lock candidate uses the factual Scarlett NativeDB GET_CLOSEST_VEHICLE signature; [citizenfx/natives GET_CLOSEST_VEHICLE reference](https://github.com/citizenfx/natives/blob/master/VEHICLE/GetClosestVehicle.md) is consulted only for the conventional GTA V filter value, not evidence of VI behavior. No code from that reference is copied.

- [Project Mandy armor qualification research](https://github.com/d8ahazard/ProjectMandy/blob/cdbcb143ed27ddfdcfff3a9cceaa0e408e4fe84b/tools/qualify_features.py) and [owned armor notes in source](https://github.com/d8ahazard/ProjectMandy/blob/cdbcb143ed27ddfdcfff3a9cceaa0e408e4fe84b/src/trainer/owned_armor.hpp): factual native binding RVAs, read-only code-span fingerprints, and reflection type identifier for CArmourPart. Independent Rust diagnostics and existing refill path, no Project Mandy implementation incorporated. Windows CNG supplies SHA-256.

- [RAGE.Tools Scarlett native research](https://github.com/ragetools/vi-natives/tree/1d278b0c233ee26a23860238f3f943b5f5e86275) and the pinned modpapi NativeDB above: individual law, ability meter and fitted vehicle mod native hashes, argument cells and published handler offsets. Offsets only corroborate independently resolved handlers; no calls via raw offsets. [Menyoo v2.8.0](https://github.com/joeplenty/menyoo-dx12/tree/142fd1b4b0e030cb41e8ae19f4634e19e9dbf0a8) is the feature reference for law wipe and tracker removal. The new Rust paths use the Scarlett native dispatcher, not copied PC memory writes.

- [Save Garage consumables/item identifiers](https://github.com/NotHGM/save-garage/tree/3f5642f4e67bf28b78f6c3d4007396c67d80af4d/engine) (GPL-3.0 with repository notices): individual factual item identifiers, labels and observed pocket limits only. No Save Garage implementation is copied; the runtime item path reuses this project's existing independently implemented Scarlett transaction worker.

- [Menyoo v3.1.0 Gym sync](https://github.com/joeplenty/menyoo-dx12/blob/260f7e9f302320a3e92046601180c6c3bcf9f7eb/src/hook.rs#L29554) (MIT): feature reference for pairing currentlevel stats with maximum attributes. The implementation uses this project's existing Scarlett native bindings and independent verified-readback logic; no PC RVAs or sculptor code are copied. [Save Garage newer level research](https://github.com/NotHGM/save-garage/blob/dcdb5efa49f12a928abc99b80f22f10319478c39/engine/levels.py) is consulted for factual character-specific ranges and the reported Jason strength lock, not implementation code.
