# First-party BBC Micro Model B compatibility

[ADR 0064](adr/0064-original-bbc-model-b-runtime.md) authorises a portable
Model B, original guest firmware and an explicit Studio development route.
[The existing 6502 contract](eightbit-studio-6502.md#bbc-model-b-contract--adr-0054)
continues to own the MAME profile, project and media formats.

| Gate | Observable outcome |
| --- | --- |
| BBCREF-01 | Run original BASIC and ca65 assembly fixtures through the exact MAME 0.289, UK OS 1.2, BASIC II and DNFS 1.20 reference profile. Observe the BASIC marker and assembly return from fresh standard Studio SSDs. |
| BBCBOARD-01 | Verify reset, the 32 KiB public RAM map, four physical sideways ROM sockets, ROM overlays, slow accesses, VIA timing/IRQ, keyboard, CRTC/Video ULA, MODE 7 and representative bitmap output. Compare generated inputs on native and actual WASM. |
| BBCDISC-01 | Mount the same generated SSD read-only in the first-party 8271. With validated reference firmware, observe guest `CHAIN` and `*RUN`, return to the prompt and stable failure paths, then compare the named observations with BBCREF-01. |
| BBCFW-01 | The independently built MOS/BASIC/disc images execute the same workflow within stock public RAM and ROM windows. Verify original source, builder, artefact identity and the published guest interface and corpus below. |
| BBCSTUDIO-01 | Explicit local original Run handles fresh SSDs, keyboard/Escape, Stop/Restart, failures and recovery in the packaged macOS 6502 app and actual browser build. Check the original firmware and matching browser source archives, the ordinary gate and independent review. |
| BBCFUNC-01 | Exercise real arithmetic, arrays and guest assembly against the original and exact stock ROMs. Observe MODE 4, tone duration and Escape on native and WASM. Save, extract and export a working SSD without changing the build, and read the saved programme through stock DFS. |
| BBCDEBUG-01 | Build the same single-source programme on native and actual WASM. Check the canonical SSD against ca65 for a common corpus. Stop, step, continue and pause a source-bound 6502 guest, then observe numbered BASIC line dispatch, keyboard input and stale-request rejection through both workbenches. |

## Initial guest firmware contract

- Retain the BBC's 32 KiB of RAM and its memory-mapped I/O. Use the fixed
  MOS window and sideways ROM slots. Stock programmes and SSD exports may
  call only public guest addresses and depend only on stock interfaces.
- Establish the exact MOS ABI before firmware implementation. The first vectors
  cover `OSWRCH`, `OSRDCH`, `OSNEWL`, `OSBYTE`, `OSWORD`, `OSFILE`, `OSFIND`,
  `OSBGET` and `OSCLI` as used by console I/O, timing, keyboard, file loading,
  `*CAT`, `*EXEC` and `*RUN`. Record arguments, returned registers/flags,
  parameter-block effects and unsupported reasons against the manuals and
  independent reference observations.
- The first BASIC II corpus covers numbered-line entry/replacement/deletion,
  `LIST`, `NEW`, `RUN`, `PRINT`, `INPUT`, integer and string scalars,
  arithmetic/comparisons, `IF`, `FOR`/`NEXT`, `GOTO`, `GOSUB`/`RETURN`,
  `PROC`/`FN`, `DATA`/`READ`/`RESTORE`, `END`, `CHAIN` and Escape. Measure
  token compatibility, normal output and relevant workspace/overflow/error
  handling. Real numbers, arrays, the BASIC II inline assembler, additional
  VDU/graphics commands and broader language compatibility need their own
  cases before their capabilities are advertised.
- The initial media profile uses the generated 200 KiB, single-sided 80-track
  SSD with `!BOOT` and `PROGRAM`. Verify stock MAME with supplied firmware and
  first-party board with supplied firmware before qualifying the combined
  original board and firmware. Physical Model B, other platforms and general
  historical software compatibility require their own observations.

The first guest conformance programmes can call these documented MOS entry
points from ordinary user RAM. Each fixture should record only the published
effects and its own output markers. Undefined flags and private ROM addresses
are outside the contract.

| MOS entry | Initial conformance case |
| --- | --- |
| `OSWRCH &FFEE`, `OSNEWL &FFE7` | Write a named MODE 7 marker from A, then confirm line-feed/carriage-return and documented register preservation. |
| `OSRDCH &FFE0` | Verify a key reaches A with carry clear, and Escape returns A=`&1B` with carry set. |
| `OSBYTE &FFF4`, `OSWORD &FFF1` | Exercise Escape acknowledgement, line input and reading the five-byte elapsed-time value into guest RAM. |
| `OSFIND &FFCE`, `OSBGET &FFD7` | Open an input file using a carriage-return-terminated name at X/Y, read bytes by channel in Y and observe carry set with A=`&FE` at end of file. |
| `OSFILE &FFDD`, `OSCLI &FFF7` | Pass the published load parameter block and a carriage-return-terminated command via X/Y. Observe bytes at the destination and the `*CAT`, `*EXEC` and `*RUN` results on read-only media. |

The [BBC Microcomputer System User Guide](https://clp.bbcrewind.co.uk/media/BBCUserGuide-1.00.pdf#page=456)
documents the entry points, vectors and parameter blocks. The
[Disc Filing System User Guide](https://chrisacorns.computinghistory.org.uk/docs/Acorn/Manuals/Acorn_DiscSystemUGI2.pdf)
documents the disc operations. The table gives the fixture assertions for
BBCFW-01.

## Board checkpoint

The Acorn crate contains an independently authored portable development board.
It uses the shared bus-cycle NMOS 6502, 32 KiB of RAM, the MOS/I/O overlay and
four mirrored sideways sockets. It clocks the two VIA timer subsets, keyboard,
video sync and the 8271 as the CPU runs. The bounded renderer captures an
alphanumeric MODE 7 or a one-bit MODE 0/4-style snapshot. MODE 7 accepts an
explicit normalised glyph table, ten five-bit rows for each code &20–&7F.
Raw historical glyph encoding, exact interlace, cursor, mosaics, analogue
output and wider video modes need their own qualification.

The read-only 8271 subset implements drive-zero seek/read, setup, status and
result registers with per-byte NMI. Rotation, flux, exact drive timing,
other geometries, motor control and DMA are outside this checkpoint. The
VIAs cover the board's timers, port direction and relevant IRQ inputs.
Serial shifting, port input latches and external handshake devices are omitted.
The warm-reset model supports the observed Shift+Break disc-boot sequence.
With serial transport disabled, the ACIA returns a fixed idle status with an
empty transmitter and no receive interrupt. The unconnected TUBE window reads
&FE, matching the observed MAME profile. Other unimplemented SHEILA accesses
also return &FE as a deterministic board default. Empty FRED/JIM and sideways
ROM reads return &FF. Keyboard PA7 reads the selector's physical level during
a directed scan, including when the VIA configures that bit as an output.

On 27 November 2026, the hash-verified stock firmware reached the BASIC prompt
on the native first-party board. MAME and the first-party board booted SSDs
built from the same original BASIC and ca65 fixtures and returned to the prompt.
The first-party board also reported `File not found` for a disc missing `!BOOT`
and recovered after mounting the correct disc and resetting with Shift held.
This qualifies the named reference workflows in BBCREF-01 and BBCDISC-01.

The ordinary IDE routes continue to select MAME. See [dated verification](testing.md#first-party-bbc-supplied-rom-boot--27-november-2026)
for the supplied-ROM evidence.

## Original development firmware

This section records the phase 4 profile 1 checkpoint. The first-party source
lives in `families/acorn/firmware/original`. The MOS and
read-only DFS routines share the fixed ROM window. BASIC II runs in sideways
socket 3. The board uses the existing 32 KiB of RAM, the 8271 sector interface,
and the independently drawn MODE 7 glyphs. The host supplies the SSD and
physical key states. The guest does the catalogue search, loads files,
interprets BASIC and calls machine code. The profile is
`eightbit-bbc-model-b-original-1`.

The compatibility contract covers documented entry points and the named
integer, string, control-flow and editor cases above. Integers are signed
32-bit values. Strings hold up to 63 bytes, with 16 dynamic scalar slots in
addition to `A%`–`Z%` and up to one integer parameter per `PROC` or `FN`.
Real numbers, arrays, inline assembly, additional display modes, sound and
DFS writes are later increments. The MODE 7 renderer uses our own character
shapes. The limited guest DFS supports drive
zero, the default `$` directory, one open input channel, and CR-terminated
`*EXEC` text up to 240 bytes. `OSFILE` and `*RUN` constrain loads to the
programme window `&1900`–`&2FFF`. Invalid file calls report carry or a filing
message in this profile. OSWORD line and clock buffers must stay in writable
`&0800`–`&7BFF`.

Run the reproducibility check on macOS or Linux with absolute paths to the
installed cc65 2.19 `ca65` and `ld65`.

```sh
python3 scripts/build-bbc-original.py --check --ca65 /absolute/ca65 --ld65 /absolute/ld65
```

`--verify` checks the checked-in image against the source and builder receipt
without running cc65. `--publish` explicitly updates the locally generated
repository image and receipt after intentional source edits. Third-party ROMs
are test inputs to the separate reference gates and remain outside both the
original build and the distribution archives.

## Studio development Run

In the desktop Emulator panel, **Run original BBC (development)** rebuilds
the current BASIC or ca65 project and admits the exact current SSD. In the
browser, **Original BBC (development)** in the Project emulator selector
plays a checked BASIC build. Its worker recompiles the source and checks
both the source and SSD fingerprints. Both hosts boot using Shift+Break on
the portable board, with the guest reading the mounted SSD through the 8271.
Ordinary desktop and browser Run select MAME with the supplied firmware.

The shared presenter routes physical keyboard input and Escape and offers a
command field and MODE 7 screen text. Reset reboots the mounted disc. Desktop Restart rebuilds,
and browser Stop followed by Play creates a new session for the checked
build. Stop releases the guest and its display. Closing the separate
desktop emulator window docks the live session back into Studio.

The [phase 5 verification](testing.md#original-bbc-studio-run--27-november-2026)
records the browser and packaged macOS journeys under BBCSTUDIO-01.

## Development profile 2

[ADR 0065](adr/0065-bbc-model-b-language-media-and-display.md) extends the
original firmware while retaining the MODE 7 display, the existing project
format and the same default read-only Studio SSD.

- The tested BASIC subset supports five-byte binary real values, decimal and
  scientific literals, mixed arithmetic and comparisons, `ABS`, `INT`, and
  real `PRINT`, `INPUT` and `READ`. Integer-only contexts remain checked.
- `DIM` supports up to eight integer, real or string arrays, with one or two
  dimensions and inclusive subscripts through 255 within available guest RAM.
  Strings hold up to 63 bytes. The original MOS checks the active BASIC heap
  before MODE 4 can clear bitmap memory.
- The guest inline assembler supports two-pass NMOS 6502 code, labels,
  `OPT 0` through `OPT 3`, `EQUB`, `EQUW`, `EQUD` and `EQUS`, and `CALL` through
  the CPU. Code emission uses an explicit `DIM` allocation, at most eight per
  programme. The corpus covers branch bounds and contiguous instruction/data
  bytes. `O%` relocation is a distinct future capability.
- MODE 4 uses a 320×256 bitmap. Guest `MOVE`, `DRAW` and absolute plot modes
  4, 5 and 69 use in-range logical coordinates and the existing 6845 display
  map. MODE 4 text uses the same independently drawn glyph source. The
  presenter switches its raster dimensions with the guest mode.
- `SOUND` passes through `OSWORD 7` and drives the emulated PSG via the system
  VIA. The supported tones use three channels, fixed amplitude and finite
  duration. Each channel holds four pending notes. Escape clears queued
  playback. A full queue returns a carry error if MOS timing can no longer
  drain it. The presenter plays the signed mono 44.1 kHz PCM stream when audio
  is enabled.
- **DFS disc → Read catalogue** inspects the mounted single-sided 80-track
  SSD. Select a file to extract it into a new destination. **Use writable
  copy** enables writes on the session's detached image. **Open SSD as working
  copy** validates the selected image and returns to the guest prompt after
  inserting it. Reset explicitly boots the mounted disc. `SAVE` and `LOAD`
  use original guest filing code and the 8271. Read the catalogue again after
  saving from BASIC before using **Save working SSD**. Exports use a new file.
  Stop or a fresh project Run releases the working copy.

The observed compatibility and presentation checks are recorded under
[BBCFUNC-01 in the testing record](testing.md#original-bbc-language-media-and-display--27-november-2026).

## Source assembly and debugging

[ADR 0066](adr/0066-bbc-source-assembly-and-debugging.md) defines the portable
assembler and source-owned debugger. A single `.org $1900`, documented NMOS
instructions, simple labels and bounded `.byte`, `.word` and `.res` produce
instruction starts and source line numbers alongside the canonical SSD.
Desktop can also use its configured ca65/ld65 pair for compatibility builds.
Portable expressions support decimal, `$` hexadecimal, `%` binary, character
literals, the current address `*`, bounded arithmetic and byte casts. An
unresolved forward operand uses a supported wide form unless its expression
establishes zero-page width. Branch displacements fit −128 to +127. The
programme ceiling is 5,888 bytes and the source limit is 128 KiB.

Choose a source row or mapped assembly address and start **Debug** on the
original guest. When stopped, Step performs one NMOS CPU boundary. ROM steps
and changed guest bytes never acquire a source location. A bounded physical
RAM window accompanies supported stops. Continue and Pause share the guest's
normal clock, and stale session or stop identities fail before execution.

For BASIC, choose an editor row containing a numbered line. With no selection
the first numbered row is used. Step observes actual guest line dispatch,
including a return to the caller and a jump back to the same numbered line.
The guest display accepts physical input while a line is running. The source
map is valid only while the exact checked programme is loaded. Debug media
stays read-only.

## Provenance references

- Acorn [BBC Microcomputer Model A/B Service Manual](https://chrisacorns.computinghistory.org.uk/docs/Acorn/Manuals/Acorn_BBCSMOct85_Sec1.pdf), §§3.1–3.3 and 3.6–3.10.
- MOS Technology [MCS6522 data sheet](https://atari.myftp.org/literatura/tekst_h/MOS%206522%20VIA.pdf) and Intel [8271 data sheet](https://www.theoddys.com/acorn/semiconductor_datasheets/D8271.pdf).
- BBC [Microcomputer System User Guide](https://clp.bbcrewind.co.uk/media/BBCUserGuide-1.00.pdf) and Acorn [Disc Filing System User Guide](https://chrisacorns.computinghistory.org.uk/docs/Acorn/Manuals/Acorn_DiscSystemUGI2.pdf).
