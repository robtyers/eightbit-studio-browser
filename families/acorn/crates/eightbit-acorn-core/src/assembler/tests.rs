use super::*;
use eightbit_source_core::digest;
use std::fmt::Write;

const PATH: &str = "src/assembly/main.asm";
const CORPUS: &str = r#".org $1900
start:  lda #'A'
        sta $80
        ldx #1
        lda $80,x
        ldx $80,y
        sta $1234,x
        lda ($80,x)
        lda ($80),y
        asl a
        bne start
        jsr $ffee
        jmp tail
        jmp ($3210)
tail:   rts
data:   .byte <start, >start, %10000000, "R;S", ':'
        .word data+1, $ff00
        .res 2,170
end:
"#;
const FORWARD_BYTE_CASTS: &str = "\
.org $1900
lda <done
lda >done,x
ldx >(done+1),y
lda 1+<done
lda <done+$100
rts
done: .byte 0
";

fn assemble(source: &str) -> Result<AssemblyBuild> {
    assemble_original(&crate::TARGETS[0], source, PATH, &digest(source.as_bytes()))
}

fn documented_opcode_corpus() -> (String, Vec<u8>) {
    let mnemonics = "ADC AND ASL BCC BCS BEQ BIT BMI BNE BPL BRK BVC BVS CLC CLD CLI CLV CMP CPX CPY \
                      DEC DEX DEY EOR INC INX INY JMP JSR LDA LDX LDY LSR NOP ORA PHA PHP PLA PLP \
                      ROL ROR RTI RTS SBC SEC SED SEI STA STX STY TAX TAY TXA TSX TXS TYA";
    let forms: &[(Mode, &str, &[u8])] = &[
        (Mode::Implied, "", &[]),
        (Mode::Accumulator, " A", &[]),
        (Mode::Immediate, " #$42", &[0x42]),
        (Mode::ZeroPage, " $42", &[0x42]),
        (Mode::ZeroPageX, " $42,X", &[0x42]),
        (Mode::ZeroPageY, " $42,Y", &[0x42]),
        (Mode::Absolute, " $1234", &[0x34, 0x12]),
        (Mode::AbsoluteX, " $1234,X", &[0x34, 0x12]),
        (Mode::AbsoluteY, " $1234,Y", &[0x34, 0x12]),
        (Mode::Indirect, " ($1234)", &[0x34, 0x12]),
        (Mode::IndexedIndirect, " ($42,X)", &[0x42]),
        (Mode::IndirectIndexed, " ($42),Y", &[0x42]),
        (Mode::Relative, " *+2", &[0]),
    ];
    let mut source = String::from(".org $1900\n");
    let mut expected = Vec::new();
    for name in mnemonics.split_ascii_whitespace() {
        for &(mode, operand, bytes) in forms {
            if let Some(byte) = opcode(name, mode) {
                writeln!(source, "{name}{operand}").unwrap();
                expected.push(byte);
                expected.extend(bytes);
            }
        }
    }
    (source, expected)
}

#[test]
fn all_documented_nmos_opcodes_assemble_and_map() {
    let (source, code) = documented_opcode_corpus();
    let build = assemble(&source).unwrap();
    assert_eq!(build.code, code);
    assert_eq!(build.map.instructions.len(), 151);
}

#[test]
fn template_builds() {
    let build = assemble(crate::PROFILES[0].assembly_template).unwrap();
    assert_eq!(
        build.code,
        [0xa9, 65, 0x20, 0xee, 0xff, 0xa9, 13, 0x20, 0xe7, 0xff, 0x60]
    );
    assert_eq!(
        crate::dfs::generated_program(&build.media),
        Some((build.code.as_slice(), true))
    );
}

#[test]
fn source_map_and_ssd_bind_exact_opcode_start_addresses() {
    let build = assemble(CORPUS).unwrap();
    assert_eq!(
        build.code,
        [
            0xa9, 65, 0x85, 0x80, 0xa2, 1, 0xb5, 0x80, 0xb6, 0x80, 0x9d, 0x34, 0x12, 0xa1, 0x80,
            0xb1, 0x80, 0x0a, 0xd0, 0xec, 0x20, 0xee, 0xff, 0x4c, 0x1d, 0x19, 0x6c, 0x10, 0x32,
            0x60, 0, 0x19, 0x80, b'R', b';', b'S', b':', 0x1f, 0x19, 0, 0xff, 170, 170,
        ]
    );
    assert_eq!(build.media.len(), crate::dfs::IMAGE_SIZE);
    assert_eq!(
        crate::dfs::generated_program(&build.media),
        Some((build.code.as_slice(), true))
    );
    let map = &build.map;
    assert_eq!(map.schema_version, 1);
    assert_eq!(map.origin, ORIGIN);
    assert_eq!(map.source_path, PATH);
    assert_eq!(map.revision, digest(CORPUS.as_bytes()));
    assert_eq!(map.code_bytes, build.code.len());
    assert_eq!(map.code_sha256, digest(&build.code));
    let expected = [
        0x1900, 0x1902, 0x1904, 0x1906, 0x1908, 0x190a, 0x190d, 0x190f, 0x1911, 0x1912, 0x1914,
        0x1917, 0x191a, 0x191d,
    ];
    assert_eq!(
        map.instructions
            .iter()
            .map(|instruction| (instruction.line, instruction.address))
            .collect::<Vec<_>>(),
        (2..=15).zip(expected).collect::<Vec<_>>()
    );
    assert_eq!(
        map.symbols,
        BTreeMap::from([
            ("start".into(), 0x1900),
            ("tail".into(), 0x191d),
            ("data".into(), 0x191e),
            ("end".into(), 0x192b),
        ])
    );
    let repeat = assemble(CORPUS).unwrap();
    assert_eq!(repeat.code, build.code);
    assert_eq!(repeat.map, build.map);
    assert_eq!(repeat.media, build.media);
}

#[test]
fn integer_expressions_and_address_width_remain_deterministic() {
    let build = assemble(
        ".org $1900\nstart: lda next-$1900\nLDA $42,Y\nnext: lda start-$1900\n\
         lda #<(next+1)\nlda #>next\n.byte 1+2*3, (1+2)*3, %1100&7, $aa^$ff, 1|2\n\
         .word *\n",
    )
    .unwrap();
    // Forward layout keeps its wide instruction even after the label resolves to zero page.
    assert_eq!(
        build.code,
        [
            0xad, 6, 0, 0xb9, 0x42, 0, 0xa5, 0, 0xa9, 7, 0xa9, 0x19, 7, 9, 4, 0x55, 3, 0x11, 0x19
        ]
    );
}

#[test]
fn forward_byte_casts_select_zero_page_before_labels_resolve() {
    let build = assemble(FORWARD_BYTE_CASTS).unwrap();
    assert_eq!(
        build.code,
        [
            0xa5, 0x0c, 0xb5, 0x19, 0xb6, 0x19, 0xa5, 0x0d, 0xad, 0x0c, 1, 0x60, 0
        ]
    );
    assert_eq!(build.map.symbols["done"], 0x190c);
}

#[test]
fn relative_target_and_programme_boundaries_are_exact() {
    let forward = assemble(".org $1900\nbne last\n.res 127\nlast: rts\n").unwrap();
    assert_eq!(forward.code[..2], [0xd0, 0x7f]);
    let backward = assemble(".org $1900\nstart: .res 126\nbne start\n").unwrap();
    assert_eq!(backward.code[126..], [0xd0, 0x80]);
    for source in [
        ".org $1900\nbne last\n.res 128\nlast: rts\n",
        ".org $1900\nstart: .res 127\nbne start\n",
    ] {
        assert!(
            assemble(source)
                .err()
                .unwrap()
                .message
                .contains("signed 8-bit")
        );
    }
    let full = assemble(".org $1900\nrts\n.res 5887,$a5\nend:\n").unwrap();
    assert_eq!(full.code.len(), PROGRAM_LIMIT);
    assert_eq!(full.code[0], 0x60);
    assert!(full.code[1..].iter().all(|&byte| byte == 0xa5));
    assert_eq!(full.map.symbols["end"], 0x3000);
    assert!(assemble(".org $1900\nrts\n.res 5888\n").is_err());
}

#[test]
fn invalid_lines_never_yield_executable_media() {
    for source in [
        "",
        "nop",
        ".org $1901\nnop",
        ".org $1900\n.org $1900\nnop",
        ".org $1900\n.res 0",
        ".org $1900\n: nop",
        ".org $1900\na: nop\na: rts",
        ".org $1900\nfoo: rts\njsr Foo",
        ".org $1900\nlda #missing",
        ".org $1900\nsta #5",
        ".org $1900\nsta ($80,y)",
        ".org $1900\nlda ($100),y",
        ".org $1900\nlda #256",
        ".org $1900\n.word $10000",
        ".org $1900\n.byte 1,",
        ".org $1900\n.byte \"unterminated",
        ".org $1900\n.byte 1/0",
        ".org $1900\n.byte 2147483647+1",
        ".org $1900\n.res -1",
        ".org $1900\n.res future\nfuture: nop",
        ".org $1900\n.res 1,256",
        ".org $1900\n.include \"private.s\"",
        ".org $1900\nstz $80",
        ".org $1900\nnop rts",
        ".org $1900\n;£\nnop",
        ".org $1900\nnop\0",
    ] {
        assert_eq!(
            assemble(source).err().unwrap().code,
            "DBBC106",
            "{source:?}"
        );
    }
    for (source, detail) in [
        ("\n".repeat(MAX_SOURCE + 1), "128 KiB"),
        (
            format!(".org $1900\n;{}", "a".repeat(MAX_LINE)),
            "bounded ASCII",
        ),
        (
            format!(".org $1900\n.byte {}1{}", "(".repeat(33), ")".repeat(33)),
            "nesting",
        ),
    ] {
        assert!(assemble(&source).err().unwrap().message.contains(detail));
    }
}

#[test]
fn assembled_ssd_runs_on_the_original_guest_and_returns_to_basic() {
    use crate::original_session::{Command, Request, Session};

    let build = assemble(
        ".org $1900\n ldx #0\nloop: lda message,x\n beq done\n jsr $ffee\n inx\n bne loop\n\
         done: jsr $ffe7\n rts\nmessage: .byte \"BBC ASSEMBLED\",0\n",
    )
    .unwrap();
    let digest = digest(&build.media);
    let mut session = Session::from_ssd(7, build.media, &digest, || false).unwrap();
    let mut observed = false;
    for _ in 0..60 {
        let frame = session
            .command(Request {
                schema_version: 1,
                session_id: 7,
                command: Command::Advance { cycles: 40_000 },
            })
            .unwrap();
        assert_eq!(frame.state, "running");
        if let Some((_, following)) = frame.text.split_once("BBC ASSEMBLED")
            && following.lines().skip(1).any(|line| line.starts_with('>'))
        {
            observed = true;
            break;
        }
    }
    assert!(observed);
}

#[cfg(feature = "native")]
mod native {
    use super::*;
    use std::{fs, sync::atomic::AtomicBool};

    static ENGINE: eightbit_source::Engine = eightbit_source::Engine {
        product: "Eightbit Studio 6502",
        families: &[&crate::FAMILY],
        foreign_manifests: &[],
    };

    #[test]
    fn tool_free_build_publishes_matching_map_code_and_disc() {
        let directory = tempfile::tempdir().unwrap();
        let project = ENGINE
            .create(
                directory.path(),
                "portable-bbc",
                "acorn",
                "bbc-model-b",
                "assembly",
            )
            .unwrap();
        let project = ENGINE
            .save(&project.root, &project.revision, CORPUS)
            .unwrap();
        let build = ENGINE
            .build(&project.root, None, &AtomicBool::new(false))
            .unwrap();
        let portable = (crate::PROFILES[0].original_assembler.unwrap())(
            crate::PROFILES[0].target,
            &project.source,
            &project.source_path,
            &project.revision,
        )
        .unwrap();
        assert_eq!(build.tool_version, TOOL_VERSION);
        assert_eq!(build.source_map(), Some(&portable.map));
        assert_eq!(
            fs::read(project.root.join(".studio/build/program.bin")).unwrap(),
            portable.code
        );
        let published_map: SourceMap = serde_json::from_slice(
            &fs::read(project.root.join(".studio/build/debug-map.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(published_map, portable.map);
        assert_eq!(
            ENGINE
                .fresh_media(&project.root, &build.revision, &build.sha256)
                .unwrap(),
            portable.media
        );
        let project = ENGINE
            .save(
                &project.root,
                &project.revision,
                ".org $1900\nlda #missing\n",
            )
            .unwrap();
        assert!(
            ENGINE
                .build(&project.root, None, &AtomicBool::new(false))
                .is_err()
        );
        assert!(
            ENGINE
                .fresh_media(&project.root, &build.revision, &build.sha256)
                .is_err()
        );
        assert_eq!(
            fs::read(project.root.join(&build.media)).unwrap(),
            portable.media
        );
    }

    #[test]
    #[ignore = "requires explicit EIGHTBIT_CA65 pointing to cc65 2.19 ca65"]
    fn real_cc65_matches_portable_bbc_corpus_and_retains_explicit_route() {
        let ca = std::env::var_os("EIGHTBIT_CA65")
            .map(std::path::PathBuf::from)
            .expect("Set EIGHTBIT_CA65");
        let cancel = AtomicBool::new(false);
        let directory = tempfile::tempdir().unwrap();
        let project = ENGINE
            .create(
                directory.path(),
                "ca65-bbc",
                "acorn",
                "bbc-model-b",
                "assembly",
            )
            .unwrap();
        let (all_opcodes, _) = documented_opcode_corpus();
        let mut project = project;
        for source in [CORPUS, FORWARD_BYTE_CASTS, &all_opcodes] {
            project = ENGINE
                .save(&project.root, &project.revision, source)
                .unwrap();
            let portable = ENGINE.build(&project.root, None, &cancel).unwrap();
            let external = ENGINE.build(&project.root, Some(&ca), &cancel).unwrap();
            assert_eq!(external.tool_version, "ca65/ld65 2.18");
            assert!(external.source_map().is_none());
            assert_eq!(external.sha256, portable.sha256);
            let media = ENGINE
                .fresh_media(&project.root, &external.revision, &external.sha256)
                .unwrap();
            assert_eq!(media, assemble(source).unwrap().media);
        }

        let source = ".org $1900\nlda #$80 >> 4\nrts\n";
        let project = ENGINE
            .save(&project.root, &project.revision, source)
            .unwrap();
        assert!(ENGINE.build(&project.root, None, &cancel).is_err());
        let external = ENGINE.build(&project.root, Some(&ca), &cancel).unwrap();
        let media = ENGINE
            .fresh_media(&project.root, &external.revision, &external.sha256)
            .unwrap();
        assert_eq!(
            crate::dfs::generated_program(&media),
            Some(([0xa9, 8, 0x60].as_slice(), true))
        );
    }
}
