# Sources and attribution

This project is distributed under MIT. The small Rust implementation draws on:

- [oakboat/gta6master](https://github.com/oakboat/gta6master/tree/c274e4d0ee0753a1a52e620675276633a5c7c5b8):
  PE exception-directory hash extraction, Scarlett image identity,
  script UpdateAll signature and individual action/native ABI research.
  See [license](licenses/gta6master-MIT.txt).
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
