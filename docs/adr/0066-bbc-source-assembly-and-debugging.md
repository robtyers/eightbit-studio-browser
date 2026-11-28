# ADR 0066 — BBC source assembly and debugging

- **Status** — Accepted phase 7 scope, 27 November 2026.
- **Extends** — ADRs 0054, 0055, 0064 and 0065.

Add a portable assembler for the exact BBC Model B project target. It emits
documented NMOS 6502 instructions and bounded data from one source file with
the fixed `$1900` origin. It retains the schema-1 `bbc.toml`, `$3000` programme
ceiling and canonical bootable 200 KiB DFS SSD. The existing schema-1 source
map identifies instruction starts in the exact emitted bytes. Configured
ca65/ld65 builds remain available with their current compatibility contract.
Browser assembly and tool-free native assembly use the portable assembler.
Ordinary MAME Run and its separately supplied ROMs remain available.

Debug on the explicit original BBC runtime. Build and bind the breakpoint
to the current project, source, output and session before executing. Support
instruction breakpoints, step, continue and pause on the real NMOS CPU. A
stopped snapshot may show registers and a bounded physical RAM window. Map
only validated source instruction starts. Stop, Reset and stale requests
must have explicit ownership and recovery behaviour. Existing MAME and
ca65 routes have no BBC source debugger.

Then add BASIC line debugging on the same original board. Use a bounded,
source-built firmware observation to detect dispatch of an authenticated
loaded line. Resolve editor rows against numbered source and allow one line
breakpoint and line stepping, including physical keyboard input during a
running session. Keep guest RAM, public MOS APIs and project format intact.

Both hosts use the existing workbench presentation and Rust-owned debugger.
The debug session boots a read-only exact SSD. Qualify independently on
native and actual WebAssembly, through the local desktop and browser
workbenches and with byte comparisons against supported ca65 fixtures.
Package qualification, default promotion and publication remain separate.
