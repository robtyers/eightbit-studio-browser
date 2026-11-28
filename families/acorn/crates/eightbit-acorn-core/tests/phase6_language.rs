#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]
//! Original BASIC II fixtures shared between source-built and opt-in stock ROM runs.

use eightbit_acorn_core::{basic, dfs, model_b::ModelB};

const REALS: &str = r#"10 MODE 7
20 A=.5+1.25:B=7/2:C=-1.25*2:D=2E-3*1000
30 IF A<>1.75 OR B<>3.5 OR C<>-2.5 THEN PRINT "WRONG REAL":END
40 PRINT "REAL ";A;",";B;",";C;",";D
50 J%=-1.9
60 IF J%=-1 AND INT(-13.3)=-14 AND ABS(-.5)=.5 THEN PRINT "COERCION OK"
70 READ N,P
80 PRINT "DATA ";N;",";P
90 PROCformal(42)
94 PRINT "FUNCTION ";FNformal(3)
95 PRINT "RESTORED ";A
100 PRINT "REAL DONE"
110 END
120 DATA 1.25,-2.5E1
130 DEF PROCformal(A)
140 PRINT "FORMAL ";A
150 ENDPROC
160 DEF FNformal(A)=A*2
"#;

const ARRAYS: &str = r#"10 MODE 7
20 DIM I%(2),R(1,2),S$(1)
30 I%=44
40 PRINT "ZERO ";I%(0);",";R(0,2);",";S$(0);"."
50 I%(2)=11:R(1,2)=I%(2)/4:S$(0)="ARRAY"
60 PRINT "CELLS ";I%;",";I%(2);",";R(1,2);",";S$(0)
70 READ I%(0),R(0,2),S$(1)
80 PRINT "DATA ";I%(0);",";R(0,2);",";S$(1)
90 PRINT "NESTED ";I%(I%(0))
100 PRINT "DIM DONE"
110 END
120 DATA 2,-.25,"READ"
"#;

const ASSEMBLER: &str = r#"10 MODE 7
20 DIM code% 63
30 FOR pass%=0 TO 2 STEP 2
40 P%=code%
50 [OPT pass%
60 LDA #65:AND #&7F:EOR #0:BNE show
70 LDA #88
80 .show JSR &FFEE
90 JSR &FFE7:RTS
100 EQUB &9A:EQUW &1234:EQUD &12345678:EQUS "DATA"
110 ]
120 NEXT
130 CALL code%
140 PRINT "INLINE DONE"
150 END
"#;

const EMITTED: &[u8] = &[
    0xa9, 65, 0x29, 0x7f, 0x49, 0, 0xd0, 2, 0xa9, 88, 0x20, 0xee, 0xff, 0x20, 0xe7, 0xff, 0x60,
    0x9a, 0x34, 0x12, 0x78, 0x56, 0x34, 0x12, b'D', b'A', b'T', b'A',
];

fn start(mut machine: ModelB, image: Vec<u8>) -> ModelB {
    machine.mount_disc(image).unwrap();
    assert!(machine.set_key(0, 0, true));
    machine.reset().unwrap();
    machine.run(350_000, || false).unwrap();
    assert!(machine.set_key(0, 0, false));
    machine
}

fn programme(machine: ModelB, source: &str) -> ModelB {
    start(
        machine,
        dfs::package(&basic::compile(source).unwrap(), false).unwrap(),
    )
}

fn console(machine: ModelB, commands: &[u8]) -> ModelB {
    assert!(commands.len() <= 240);
    let mut disc = dfs::package(&[13, 255], false).unwrap();
    disc[276] = u8::try_from(commands.len()).unwrap();
    disc[512..512 + commands.len()].copy_from_slice(commands);
    start(machine, disc)
}

fn screen(machine: &ModelB) -> String {
    let mut output = String::with_capacity(1025);
    for row in machine.ram()[0x7c00..0x7fe8].chunks_exact(40) {
        for cell in row {
            let byte = cell & 0x7f;
            output.push(if byte.is_ascii_control() {
                ' '
            } else {
                char::from(byte)
            });
        }
        output.push('\n');
    }
    output
}

fn observe(machine: &mut ModelB, marker: &str) -> String {
    for _ in 0..30 {
        machine.run(100_000, || false).unwrap();
        let text = screen(machine);
        if text
            .find(marker)
            .is_some_and(|position| text[position..].contains("\n>"))
        {
            return text;
        }
    }
    panic!(
        "BBC programme did not return after {marker}.\n{}",
        screen(machine)
    );
}

fn observe_reals(firmware: ModelB) {
    let mut machine = programme(firmware, REALS);
    let text = observe(&mut machine, "REAL DONE");
    assert!(!text.contains("WRONG REAL"));
    for marker in [
        "REAL 1.75,3.5,-2.5,2",
        "COERCION OK",
        "DATA 1.25,-25",
        "FORMAL 42",
        "FUNCTION 6",
        "RESTORED 1.75",
    ] {
        assert!(text.contains(marker), "{marker} missing from\n{text}");
    }
}

fn observe_arrays(firmware: ModelB) {
    let mut machine = programme(firmware, ARRAYS);
    let text = observe(&mut machine, "DIM DONE");
    for marker in [
        "ZERO 0,0,.",
        "CELLS 44,11,2.75,ARRAY",
        "DATA 2,-0.25,READ",
        "NESTED 11",
    ] {
        assert!(text.contains(marker), "{marker} missing from\n{text}");
    }
}

fn observe_inline_assembler(firmware: ModelB) {
    let mut machine = programme(firmware, ASSEMBLER);
    let text = observe(&mut machine, "INLINE DONE");
    assert!(text.lines().any(|line| line.trim() == "A"));
    assert!(!text.lines().any(|line| line.trim() == "X"));
    assert!(
        machine.ram()[0x1900..0x7c00]
            .windows(EMITTED.len())
            .any(|candidate| candidate == EMITTED)
    );
}

#[test]
fn original_bbc_real_arithmetic_and_coercion() {
    observe_reals(ModelB::power_on_original().unwrap());
}

#[test]
fn original_bbc_real_and_array_console_inputs_and_error_recovery() {
    let commands = b"DIM I%(1),R(1,2),S$(1)\rINPUT I%(0),R(1,2),S$(1)\r8,1.75,\"MIXED\"\rPRINT I%(0);\",\";R(1,2);\",\";S$(1)\rPRINT I%(2)\rDIM I%(2)\rPRINT Q(0)\rPRINT 10/0\rPRINT 2E+\rPRINT \"CONSOLE DONE\"\r";
    let mut machine = console(ModelB::power_on_original().unwrap(), commands);
    let text = observe(&mut machine, "CONSOLE DONE");
    for marker in [
        "8,1.75,MIXED",
        "Bad subscript",
        "Array already dimensioned",
        "Array not dimensioned",
        "Division by zero",
        "Syntax error",
    ] {
        assert!(text.contains(marker), "{marker} missing from\n{text}");
    }
}

#[test]
fn original_bbc_array_store_read_and_subscript_evaluation() {
    observe_arrays(ModelB::power_on_original().unwrap());
}

#[test]
fn original_bbc_integer_for_rejects_a_body_that_replaces_its_counter_with_real() {
    let commands = b"10 FOR I=1 TO 2:I=.5:NEXT I\rRUN\rPRINT \"LOOP RECOVERED\"\r";
    let mut machine = console(ModelB::power_on_original().unwrap(), commands);
    assert!(observe(&mut machine, "LOOP RECOVERED").contains("Type mismatch at line 10"));
}

#[test]
fn original_bbc_inline_assembler_emits_real_code_and_calls_guest_rts() {
    observe_inline_assembler(ModelB::power_on_original().unwrap());
}

#[test]
fn original_bbc_inline_assembler_rejects_bad_ranges_and_missing_labels() {
    let commands = b"DIM code% 1\rP%=code%:[OPT 2:LDA #65:JSR &FFEE:]\rP%=code%:[OPT 2:JMP missing:]\rP%=code%:[OPT 2:BNE code%+130:]\rP%=code%:[OPT 2:STA #65:]\rP%=code%:[OPT 2:RTS:]:CALL code%\rPRINT \"BOUNDS DONE\"\r";
    let mut machine = console(ModelB::power_on_original().unwrap(), commands);
    let text = observe(&mut machine, "BOUNDS DONE");
    for marker in [
        "Out of range",
        "Undefined assembler label",
        "Bad addressing mode",
    ] {
        assert!(text.contains(marker), "{marker} missing from\n{text}");
    }
}

#[test]
fn original_bbc_inline_assembler_addressing_modes_and_signed_branch_edges() {
    let source = r#"10 MODE 7
20 DIM code% 255
30 P%=code%:[OPT 2:BNE code%+129:]
40 P%=code%+126:[OPT 2:BNE code%:]
50 P%=code%+2
60 [OPT 3:ASL A:LDA &12,X:STX &22,Y:LDA &12,Y
70 ADC (&80,X):STA (&82),Y:JMP (&1234):]
80 PRINT "ADDRESS DONE"
"#;
    let mut machine = programme(ModelB::power_on_original().unwrap(), source);
    let text = observe(&mut machine, "ADDRESS DONE");
    assert!(text.contains(" 0A") && text.contains(" B5 12") && text.contains(" 6C 34 12"));
    let expected = [
        0xd0, 0x7f, 0x0a, 0xb5, 0x12, 0x96, 0x22, 0xb9, 0x12, 0x00, 0x61, 0x80, 0x91, 0x82, 0x6c,
        0x34, 0x12,
    ];
    let base = machine.ram()[0x1900..0x5800]
        .windows(expected.len())
        .position(|candidate| candidate == expected)
        .expect("Original assembled machine code");
    assert_eq!(&machine.ram()[0x1900 + base + 126..][..2], [0xd0, 0x80]);
}

#[test]
fn original_bbc_mos_mode_switch_checks_the_live_basic_heap_for_all_callers() {
    let commands = b"DIM S$(255)\rS$(255)=\"KEEP\"\rMODE 4\rPRINT \"ONE \";S$(255)\rVDU 65,22,4\rPRINT \"TWO \";S$(255)\rVDU 65,22:VDU 4\rPRINT \"SPLIT \";S$(255)\rDIM Q% 31\rP%=Q%:[LDA #22:JSR &FFEE:LDA #4:JSR &FFEE:RTS:]:CALL Q%\rPRINT \"RAW \";S$(255)\r";
    let mut machine = console(ModelB::power_on_original().unwrap(), commands);
    let text = observe(&mut machine, "RAW KEEP");
    assert_eq!(text.matches("No room").count(), 3);
    for marker in ["ONE KEEP", "TWO KEEP", "SPLIT KEEP", "RAW KEEP"] {
        assert!(text.contains(marker), "{marker} missing from\n{text}");
    }
    let frame = machine.original_frame().unwrap();
    assert_eq!((frame.width, frame.height), (240, 250));
}

#[cfg(feature = "native")]
fn stock() -> ModelB {
    use std::io::Read;

    use eightbit_acorn_core::{firmware, model_b::ROM_SIZE};

    let directory = std::path::PathBuf::from(
        std::env::var_os("EIGHTBIT_BBC_ROMS").expect("Set EIGHTBIT_BBC_ROMS"),
    );
    let expected = std::env::var("EIGHTBIT_BBC_ROM_SHA256").expect("Set EIGHTBIT_BBC_ROM_SHA256");
    let mut packed = Vec::with_capacity(4 * ROM_SIZE + 960);
    let mut framed = Vec::with_capacity(4 * ROM_SIZE + 960 + 5 * 8);
    for (name, count, _, _) in firmware::ROMS {
        let mut part = Vec::new();
        std::fs::File::open(directory.join(name))
            .unwrap()
            .take(u64::try_from(count + 1).unwrap())
            .read_to_end(&mut part)
            .unwrap();
        assert_eq!(part.len(), *count);
        framed.extend_from_slice(&u64::try_from(*count).unwrap().to_be_bytes());
        framed.extend_from_slice(&part);
        packed.extend_from_slice(&part);
    }
    firmware::validate_packed(&packed).unwrap();
    assert_eq!(eightbit_source_core::digest(&framed), expected);
    let rom = |offset| {
        Box::<[u8]>::from(&packed[offset..offset + ROM_SIZE])
            .try_into()
            .unwrap()
    };
    ModelB::power_on(
        rom(0),
        [None, None, Some(rom(2 * ROM_SIZE)), Some(rom(ROM_SIZE))],
    )
    .unwrap()
}

#[cfg(feature = "native")]
#[test]
#[ignore = "requires the opt-in exact EIGHTBIT_BBC_ROMS and EIGHTBIT_BBC_ROM_SHA256"]
fn real_stock_bbc_phase6_corpus() {
    observe_reals(stock());
    observe_arrays(stock());
    observe_inline_assembler(stock());
}
