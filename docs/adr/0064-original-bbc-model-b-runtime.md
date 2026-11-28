# ADR 0064: first-party BBC Micro Model B runtime

- **Status** — Accepted phased implementation scope, 27 November 2026.
- **Extends** — ADRs 0054 and 0055. Preserves ADRs 0032, 0045 and 0046.

Build a portable Rust model of the PAL BBC Micro Model B with 32 KiB RAM and an
Acorn 8271, then independently author guest MOS, BASIC II and disc-loading
firmware for an explicit development Run on macOS and the web. Use the existing
NMOS 6502 core with an Acorn-owned bus and peripherals. Keep the existing MAME
and user-supplied firmware routes as the ordinary compatibility paths.

The original board and firmware use the documented machine memory map and
stock ROM windows. Any extension to firmware storage requires an architecture
decision before implementation. Guest software uses published entry points and
public RAM. The host may supply a local disc and physical key input. MOS calls,
file loading and BASIC run as guest instructions. Only independently authored,
source-built and identified firmware may be admitted to original-runtime bundles.
Historical firmware remains opt-in, bounded, local and excluded from ordinary
CI, logs, persistence and distribution. Use primary manuals and lawful reference
observations as interface evidence. Do not derive code or assets from recovered
firmware or other emulators.

Reuse schema-1 `bbc.toml`, the stock-compatible single-sided DFS SSD and the
shared workbench. Desktop assembly uses ca65/ld65 and browser authoring covers
BASIC. Initial emulated discs are read-only. Other BBC models, tape, arbitrary
disc import/write-back, Econet, Tube, speech and integrated debugging require
separate scope. Linux/Windows qualification, default promotion, signing and
public release are separate decisions.

1. Specify the compatibility and provenance contract. Compare original BASIC
   and assembly fixtures against the exact existing MAME reference.
2. Establish the portable CPU/bus and board, including MODE 7, representative
   bitmap video, keyboard and interrupt timing. Use original diagnostic ROMs.
3. Boot the same Studio-generated SSD with supplied firmware through the
   first-party board and 8271. Require observed guest `CHAIN` and `*RUN` before
   qualifying the board as a reference boot route.
4. Implement and qualify original guest firmware against the published MOS
   interface and named BASIC II corpus. Qualify inline assembly separately.
5. Integrate explicit original Run only after the firmware gate. Qualify actual
   WASM, packaged macOS journeys and matching source, then obtain independent
   review. Track platform and release claims separately.

The [BBC original-runtime specification](../bbc-original-specification.md)
owns the contract, phase gates and current engineering checkpoint.
