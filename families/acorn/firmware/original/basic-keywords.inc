; Documented BBC BASIC II keyword numbers. The flags describe this
; encoder’s lexical contexts, matching the Studio source encoder.
keyword_lo:
        .byte <kw_80, <kw_81, <kw_82, <kw_83, <kw_84, <kw_85, <kw_86, <kw_87
        .byte <kw_88, <kw_89, <kw_8a, <kw_8b, <kw_8c, <kw_empty, <kw_8e, <kw_8f
        .byte <kw_90, <kw_91, <kw_92, <kw_93, <kw_94, <kw_95, <kw_96, <kw_97
        .byte <kw_98, <kw_99, <kw_9a, <kw_9b, <kw_9c, <kw_9d, <kw_9e, <kw_9f
        .byte <kw_a0, <kw_a1, <kw_a2, <kw_a3, <kw_a4, <kw_a5, <kw_a6, <kw_a7
        .byte <kw_a8, <kw_a9, <kw_aa, <kw_ab, <kw_ac, <kw_ad, <kw_ae, <kw_af
        .byte <kw_b0, <kw_b1, <kw_b2, <kw_b3, <kw_b4, <kw_b5, <kw_b6, <kw_b7
        .byte <kw_b8, <kw_b9, <kw_ba, <kw_bb, <kw_bc, <kw_bd, <kw_be, <kw_bf
        .byte <kw_c0, <kw_c1, <kw_c2, <kw_c3, <kw_c4, <kw_c5, <kw_c6, <kw_c7
        .byte <kw_c8, <kw_c9, <kw_ca, <kw_cb, <kw_cc, <kw_cd, <kw_empty, <kw_empty
        .byte <kw_empty, <kw_empty, <kw_empty, <kw_empty, <kw_d4, <kw_d5, <kw_d6, <kw_d7
        .byte <kw_d8, <kw_d9, <kw_da, <kw_db, <kw_dc, <kw_dd, <kw_de, <kw_df
        .byte <kw_e0, <kw_e1, <kw_e2, <kw_e3, <kw_e4, <kw_e5, <kw_e6, <kw_e7
        .byte <kw_e8, <kw_e9, <kw_ea, <kw_eb, <kw_ec, <kw_ed, <kw_ee, <kw_ef
        .byte <kw_f0, <kw_f1, <kw_f2, <kw_f3, <kw_f4, <kw_f5, <kw_f6, <kw_f7
        .byte <kw_f8, <kw_f9, <kw_fa, <kw_fb, <kw_fc, <kw_fd, <kw_fe, <kw_ff
keyword_hi:
        .byte >kw_80, >kw_81, >kw_82, >kw_83, >kw_84, >kw_85, >kw_86, >kw_87
        .byte >kw_88, >kw_89, >kw_8a, >kw_8b, >kw_8c, >kw_empty, >kw_8e, >kw_8f
        .byte >kw_90, >kw_91, >kw_92, >kw_93, >kw_94, >kw_95, >kw_96, >kw_97
        .byte >kw_98, >kw_99, >kw_9a, >kw_9b, >kw_9c, >kw_9d, >kw_9e, >kw_9f
        .byte >kw_a0, >kw_a1, >kw_a2, >kw_a3, >kw_a4, >kw_a5, >kw_a6, >kw_a7
        .byte >kw_a8, >kw_a9, >kw_aa, >kw_ab, >kw_ac, >kw_ad, >kw_ae, >kw_af
        .byte >kw_b0, >kw_b1, >kw_b2, >kw_b3, >kw_b4, >kw_b5, >kw_b6, >kw_b7
        .byte >kw_b8, >kw_b9, >kw_ba, >kw_bb, >kw_bc, >kw_bd, >kw_be, >kw_bf
        .byte >kw_c0, >kw_c1, >kw_c2, >kw_c3, >kw_c4, >kw_c5, >kw_c6, >kw_c7
        .byte >kw_c8, >kw_c9, >kw_ca, >kw_cb, >kw_cc, >kw_cd, >kw_empty, >kw_empty
        .byte >kw_empty, >kw_empty, >kw_empty, >kw_empty, >kw_d4, >kw_d5, >kw_d6, >kw_d7
        .byte >kw_d8, >kw_d9, >kw_da, >kw_db, >kw_dc, >kw_dd, >kw_de, >kw_df
        .byte >kw_e0, >kw_e1, >kw_e2, >kw_e3, >kw_e4, >kw_e5, >kw_e6, >kw_e7
        .byte >kw_e8, >kw_e9, >kw_ea, >kw_eb, >kw_ec, >kw_ed, >kw_ee, >kw_ef
        .byte >kw_f0, >kw_f1, >kw_f2, >kw_f3, >kw_f4, >kw_f5, >kw_f6, >kw_f7
        .byte >kw_f8, >kw_f9, >kw_fa, >kw_fb, >kw_fc, >kw_fd, >kw_fe, >kw_ff
keyword_flags:
        .byte $00, $00, $00, $00, $00, $04, $00, $00, $00, $00, $00, $06, $06, $00, $00, $01
        .byte $01, $01, $01, $01, $00, $00, $00, $00, $00, $00, $01, $00, $01, $00, $01, $01
        .byte $00, $00, $01, $01, $10, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $01
        .byte $00, $01, $00, $01, $00, $00, $00, $00, $00, $01, $00, $00, $01, $00, $00, $00
        .byte $00, $00, $00, $00, $00, $01, $02, $02, $00, $02, $01, $01, $02, $00, $00, $00
        .byte $00, $00, $00, $00, $00, $01, $00, $00, $01, $01, $01, $01, $08, $00, $00, $00
        .byte $01, $01, $00, $00, $02, $02, $00, $00, $00, $04, $00, $00, $00, $00, $00, $00
        .byte $00, $00, $10, $00, $08, $00, $01, $02, $01, $01, $01, $00, $02, $00, $00, $00
kw_empty: .byte 0
kw_80: .asciiz "AND"
kw_81: .asciiz "DIV"
kw_82: .asciiz "EOR"
kw_83: .asciiz "MOD"
kw_84: .asciiz "OR"
kw_85: .asciiz "ERROR"
kw_86: .asciiz "LINE"
kw_87: .asciiz "OFF"
kw_88: .asciiz "STEP"
kw_89: .asciiz "SPC"
kw_8a: .asciiz "TAB("
kw_8b: .asciiz "ELSE"
kw_8c: .asciiz "THEN"
kw_8e: .asciiz "OPENIN"
kw_8f: .asciiz "PTR"
kw_90: .asciiz "PAGE"
kw_91: .asciiz "TIME"
kw_92: .asciiz "LOMEM"
kw_93: .asciiz "HIMEM"
kw_94: .asciiz "ABS"
kw_95: .asciiz "ACS"
kw_96: .asciiz "ADVAL"
kw_97: .asciiz "ASC"
kw_98: .asciiz "ASN"
kw_99: .asciiz "ATN"
kw_9a: .asciiz "BGET"
kw_9b: .asciiz "COS"
kw_9c: .asciiz "COUNT"
kw_9d: .asciiz "DEG"
kw_9e: .asciiz "ERL"
kw_9f: .asciiz "ERR"
kw_a0: .asciiz "EVAL"
kw_a1: .asciiz "EXP"
kw_a2: .asciiz "EXT"
kw_a3: .asciiz "FALSE"
kw_a4: .asciiz "FN"
kw_a5: .asciiz "GET"
kw_a6: .asciiz "INKEY"
kw_a7: .asciiz "INSTR("
kw_a8: .asciiz "INT"
kw_a9: .asciiz "LEN"
kw_aa: .asciiz "LN"
kw_ab: .asciiz "LOG"
kw_ac: .asciiz "NOT"
kw_ad: .asciiz "OPENUP"
kw_ae: .asciiz "OPENOUT"
kw_af: .asciiz "PI"
kw_b0: .asciiz "POINT("
kw_b1: .asciiz "POS"
kw_b2: .asciiz "RAD"
kw_b3: .asciiz "RND"
kw_b4: .asciiz "SGN"
kw_b5: .asciiz "SIN"
kw_b6: .asciiz "SQR"
kw_b7: .asciiz "TAN"
kw_b8: .asciiz "TO"
kw_b9: .asciiz "TRUE"
kw_ba: .asciiz "USR"
kw_bb: .asciiz "VAL"
kw_bc: .asciiz "VPOS"
kw_bd: .asciiz "CHR$"
kw_be: .asciiz "GET$"
kw_bf: .asciiz "INKEY$"
kw_c0: .asciiz "LEFT$("
kw_c1: .asciiz "MID$("
kw_c2: .asciiz "RIGHT$("
kw_c3: .asciiz "STR$"
kw_c4: .asciiz "STRING$("
kw_c5: .asciiz "EOF"
kw_c6: .asciiz "AUTO"
kw_c7: .asciiz "DELETE"
kw_c8: .asciiz "LOAD"
kw_c9: .asciiz "LIST"
kw_ca: .asciiz "NEW"
kw_cb: .asciiz "OLD"
kw_cc: .asciiz "RENUMBER"
kw_cd: .asciiz "SAVE"
kw_d4: .asciiz "SOUND"
kw_d5: .asciiz "BPUT"
kw_d6: .asciiz "CALL"
kw_d7: .asciiz "CHAIN"
kw_d8: .asciiz "CLEAR"
kw_d9: .asciiz "CLOSE"
kw_da: .asciiz "CLG"
kw_db: .asciiz "CLS"
kw_dc: .asciiz "DATA"
kw_dd: .asciiz "DEF"
kw_de: .asciiz "DIM"
kw_df: .asciiz "DRAW"
kw_e0: .asciiz "END"
kw_e1: .asciiz "ENDPROC"
kw_e2: .asciiz "ENVELOPE"
kw_e3: .asciiz "FOR"
kw_e4: .asciiz "GOSUB"
kw_e5: .asciiz "GOTO"
kw_e6: .asciiz "GCOL"
kw_e7: .asciiz "IF"
kw_e8: .asciiz "INPUT"
kw_e9: .asciiz "LET"
kw_ea: .asciiz "LOCAL"
kw_eb: .asciiz "MODE"
kw_ec: .asciiz "MOVE"
kw_ed: .asciiz "NEXT"
kw_ee: .asciiz "ON"
kw_ef: .asciiz "VDU"
kw_f0: .asciiz "PLOT"
kw_f1: .asciiz "PRINT"
kw_f2: .asciiz "PROC"
kw_f3: .asciiz "READ"
kw_f4: .asciiz "REM"
kw_f5: .asciiz "REPEAT"
kw_f6: .asciiz "REPORT"
kw_f7: .asciiz "RESTORE"
kw_f8: .asciiz "RETURN"
kw_f9: .asciiz "RUN"
kw_fa: .asciiz "STOP"
kw_fb: .asciiz "COLOUR"
kw_fc: .asciiz "TRACE"
kw_fd: .asciiz "UNTIL"
kw_fe: .asciiz "WIDTH"
kw_ff: .asciiz "OSCLI"
