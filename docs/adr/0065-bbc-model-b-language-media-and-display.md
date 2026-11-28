# ADR 0065 — BBC Model B language, media and display

- **Status** — Accepted phase 6 scope, 27 November 2026.
- **Extends** — ADR 0064. Retains the existing Model B target and ADRs 0054 and 0055.

Extend the explicit original BBC Model B development runtime on desktop and
the web. BASIC arithmetic, array storage, inline assembly and filing commands
execute in original guest code. Keep the public 32 KiB RAM, MOS and sideways
ROM windows, version-1 `bbc.toml`, programme entry at `&1900` and the existing
Studio programme limit and canonical 200 KiB SSD output.

- Support a conformance corpus for BASIC II decimal and scientific literals,
  mixed arithmetic, real division, comparisons, INPUT, READ and PRINT. Extend
  the guest heap for bounded integer, real and string arrays. Inline assembly
  emits NMOS 6502 code into an explicit, checked guest allocation and executes
  through the real guest CPU. Qualify its addressing modes, passes and error
  boundaries separately from the desktop ca65 toolchain.
- Add the documented MODE 4 framebuffer and representative VDU, plotting and
  text operations. Use independently drawn glyphs. Guest `SOUND` programs the
  PSG through MOS and VIA. Supply bounded 44.1 kHz mono samples to the shared
  presenter, with timing and native/WASM parity evidence.
- Inspect and extract the supported single-sided DFS catalogue with portable
  bounded parsing. Any writable disc is an explicitly selected, session-owned
  copy of a validated SSD. Guest file save and load use the documented MOS/DFS
  path and the emulated 8271. Export writes a new copy through the host's
  explicit save operation. Ordinary project Run mounts its build read-only.

Keep media transfers separate from the frame stream and bind them to the exact
session. The frame contract admits only the supported modes and bounded audio.
The ordinary MAME route and existing project behaviour retain their settings.
Keep feature limits and results in the BBC specification and verification record.
Default promotion, source publication and installed Linux/Windows qualification
remain separate gates.
