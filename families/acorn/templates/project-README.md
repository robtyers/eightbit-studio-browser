## BBC Model B project

This project targets the UK BBC Micro Model B with 32 KB RAM, OS 1.2,
BBC BASIC II, Acorn DFS 1.20/NFS 3.00 and the 8271 controller. Build produces a
deterministic 80-track, single-sided DFS `.ssd` containing `PROGRAM` and `!BOOT`.
Export creates a new file and never overwrites an existing destination.

BASIC uses full uppercase keywords and preserves the case of variables and
strings. Number lines in increasing order from 0 to 32767. Build validates
encoding and memory bounds. BASIC checks full syntax when run. Its inline
assembler executes inside the BBC guest.

Assembly uses one `.org $1900`, documented NMOS 6502 instructions and simple
labels with `.byte`, `.word` and `.res`. Return with RTS. Studio starts in MODE 7;
code and BASIC programmes stay below $3000. Runtime variables and screen memory
still need planning. Build uses the built-in assembler when no ca65 toolchain
is configured. Debug uses the original BBC to stop and step in BASIC or
assembly source. Includes, macros, C, multiple source files, bank switching
and tape workflows are outside this target's contract.

On desktop, use **Run original BBC (development)** to boot the current build
with Studio's original firmware. Ordinary Run uses separately installed MAME
0.289 and a lawful firmware folder containing `os12.rom`, `basic2.rom`,
`dnfs120.rom`, `cm62024.bin` and `saa5050`. You can configure ca65/ld65 V2.18
from cc65 2.19 for compatibility builds. Opening the project is inert. Stop
and Restart act on Studio's owned emulator.

The browser edition opens the same BASIC or assembly project and builds and
exports its SSD. Select Original BBC under Project emulator to use Studio's
development firmware. The MAME route uses the same five firmware files in
volatile memory. Canonical Studio BASIC SSDs can also be recovered as source.
