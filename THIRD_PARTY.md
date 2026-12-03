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

- [Nereziel/menyoo-dx12 pool and packed position research](https://github.com/Nereziel/menyoo-dx12/blob/f47644654e1663e1c41f71796afbb8e65e3f8f6b/src/trainer.rs) (MIT): active vehicle slot selection and signed 32 m sector decoding, adapted to the pinned Scarlett pool layout and existing GUID converter. The Menyoo MIT notice is retained.
