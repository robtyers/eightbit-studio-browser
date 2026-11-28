; Original in-guest NMOS assembler. OPCODE_TABLE is a transcription of the
; repository's own manufacturer-derived NMOS instruction facts. Emission is
; bounded by a guest DIM reservation and never modifies source records.

ASM_ACTIVE = $17d0
ASM_OPTIONS = $17d1
ASM_EXPR = $17d2
ASM_NAME = $17d3
ASM_MODE = $17d6
ASM_OPERAND = $17d7
ASM_OPCODE = $17db
ASM_SIZE = $17dc
ASM_OUTPUT = $17dd
ASM_CHECK_END = $17e1
ASM_BYTE_COUNT = $17e3
ASM_STRING = $17e4
VAR_UNDEFINED = $17f0

PC_VAR = VAR_NUMBERS+(MAX_VARS+('P'-'A'))*4
A_VAR = VAR_NUMBERS+(MAX_VARS+('A'-'A'))*4
X_VAR = VAR_NUMBERS+(MAX_VARS+('X'-'A'))*4
Y_VAR = VAR_NUMBERS+(MAX_VARS+('Y'-'A'))*4

AM_IMP = 0
AM_ACC = 1
AM_IMM = 2
AM_ZP  = 3
AM_ZPX = 4
AM_ZPY = 5
AM_ABS = 6
AM_ABX = 7
AM_ABY = 8
AM_IND = 9
AM_IZX = 10
AM_IZY = 11
AM_REL = 12

asm_begin:
        lda #1
        sta ASM_ACTIVE
        lda #2
        sta ASM_OPTIONS
        jmp asm_step

asm_step:
        bit $ff
        jmi escape_error
        jsr peek
        cmp #13
        beq @newline
        cmp #':'
        beq @separator
        cmp #']'
        beq @close
        cmp #'.'
        beq @label
        cmp #$5c
        beq @comment
        cmp #$f4                     ; REM also leaves the remainder literal
        beq @newline
        jmp asm_statement
@separator:
        jsr advance
        jmp asm_step
@newline:
        lda RUNNING
        jeq syntax_error            ; An immediate bracket cannot await a new line.
        lda NEXTLINE
        sta SCAN
        lda NEXTLINE+1
        sta SCAN+1
        ldy #1
        lda (SCAN),y
        cmp #$ff
        jeq syntax_error
        jmp next_record
@close:
        jsr advance
        lda #0
        sta ASM_ACTIVE
        jmp finish_statement
@label:
        jsr advance
        jsr parse_identifier
        jsr intern_variable
        jsr zero_value
        lda PC_VAR
        sta VALUE
        lda PC_VAR+1
        sta VALUE+1
        jsr store_variable
        jmp asm_step
@comment:
        jsr advance
        jsr raw_peek
        cmp #':'
        beq @separator
        cmp #13
        beq @newline
        jmp @comment

asm_statement:
        jsr asm_name
        lda ASM_NAME
        cmp #'O'
        bne @data
        lda ASM_NAME+1
        cmp #'P'
        bne @opcode
        lda ASM_NAME+2
        cmp #'T'
        beq asm_options
        bne @opcode
@data:
        cmp #'E'
        bne @opcode
        lda ASM_NAME+1
        cmp #'Q'
        bne @opcode
        lda ASM_NAME+2
        cmp #'U'
        jeq asm_data
@opcode:
        jsr asm_find_mnemonic
        jsr asm_parse_operand
        jmp asm_encode_instruction

asm_options:
        jsr expression
        jsr number_only
        lda VALUE+1
        ora VALUE+2
        ora VALUE+3
        jne unsupported_error
        lda VALUE
        cmp #4
        jcs unsupported_error
        sta ASM_OPTIONS
        jmp asm_finish

; BBC tokenises AND/EOR identically inside and outside assembler brackets.
asm_name:
        jsr raw_peek
        cmp #$80
        beq @and
        cmp #$82
        beq @eor
        ldx #0
@letter:
        jsr raw_peek
        and #$df
        cmp #'A'
        jcc bad_opcode
        cmp #'Z'+1
        jcs bad_opcode
        sta ASM_NAME,x
        jsr advance
        inx
        cpx #3
        bcc @letter
        rts
@and:
        lda #'A'
        ldx #'N'
        ldy #'D'
        bne @token
@eor:
        lda #'E'
        ldx #'O'
        ldy #'R'
@token:
        sta ASM_NAME
        stx ASM_NAME+1
        sty ASM_NAME+2
        jmp advance

asm_find_mnemonic:
        ldx #0
        ldy #0
@next:
        lda ASM_NAME
        cmp asm_names,y
        bne @skip
        lda ASM_NAME+1
        cmp asm_names+1,y
        bne @skip
        lda ASM_NAME+2
        cmp asm_names+2,y
        beq @found
@skip:
        iny
        iny
        iny
        inx
        cpx #ASM_MNEMONIC_COUNT
        bcc @next
        jmp bad_opcode
@found:
        stx ASM_OPCODE
        rts

asm_parse_operand:
        lda #0
        sta ASM_OPERAND
        sta ASM_OPERAND+1
        sta ASM_OPERAND+2
        sta ASM_OPERAND+3
        jsr peek
        cmp #'#'
        jeq @immediate
        cmp #'('
        jeq @indirect
        jsr asm_end_token
        bcc @argument
        lda #AM_ACC
        jsr asm_lookup
        bcs @selected
        lda #AM_IMP
        rts
@selected:
        lda #AM_ACC
        rts
@argument:
        lda #AM_REL
        jsr asm_lookup
        bcc @accumulator
        jsr asm_expression
        lda #AM_REL
        rts
@accumulator:
        lda #AM_ACC
        jsr asm_lookup
        bcc @absolute
        jsr peek
        and #$df
        cmp #'A'
        bne @absolute
        lda P
        pha
        lda P+1
        pha
        jsr advance
        jsr peek
        jsr asm_end_token
        pla
        tax
        pla
        bcc @restore
        lda #AM_ACC
        rts
@restore:
        sta P
        stx P+1
@absolute:
        jsr asm_expression
        jsr peek
        cmp #','
        bne @not_indexed
        jsr advance
        jsr take
        and #$df
        cmp #'X'
        beq @index_x
        cmp #'Y'
        jne bad_addressing
        lda #AM_ZPY
        bne @short
@index_x:
        lda #AM_ZPX
        bne @short
@not_indexed:
        lda #AM_ZP
@short:
        sta ASM_MODE
        ldx ASM_OPERAND+1
        bne @long
        jsr asm_lookup
        bcs @zp
@long:
        lda ASM_MODE
        clc
        adc #AM_ABS-AM_ZP
        rts
@zp:
        lda ASM_MODE
        rts
@immediate:
        jsr advance
        jsr asm_expression
        lda #AM_IMM
        rts
@indirect:
        jsr advance
        jsr asm_expression
        jsr peek
        cmp #','
        beq @pre
        lda #')'
        jsr expect
        jsr peek
        cmp #','
        beq @post
        lda #AM_IND
        rts
@pre:
        jsr advance
        jsr take
        and #$df
        cmp #'X'
        jne bad_addressing
        lda #')'
        jsr expect
        lda #AM_IZX
        rts
@post:
        jsr advance
        jsr take
        and #$df
        cmp #'Y'
        jne bad_addressing
        lda #AM_IZY
        rts

asm_expression:
        jsr asm_numeric
        .repeat 4, byte
                lda VALUE+byte
                sta ASM_OPERAND+byte
        .endrepeat
        rts

asm_numeric:
        lda #1
        sta ASM_EXPR
        jsr expression
        jsr number_only
        lda #0
        sta ASM_EXPR
        rts

; A is addressing-mode ID, ASM_OPCODE is mnemonic ID. Carry reports a
; matching documented form. The table entry itself supplies the opcode.
asm_lookup:
        sta ASM_MODE
        lda #<asm_opcodes
        sta SOURCE
        lda #>asm_opcodes
        sta SOURCE+1
        ldx #ASM_OPCODE_COUNT
@entry:
        ldy #0
        lda (SOURCE),y
        cmp ASM_OPCODE
        bne @next
        iny
        lda (SOURCE),y
        cmp ASM_MODE
        bne @next
        iny
        lda (SOURCE),y
        sec
        rts
@next:
        clc
        lda SOURCE
        adc #3
        sta SOURCE
        bcc :+
        inc SOURCE+1
:       dex
        bne @entry
        clc
        rts

asm_encode_instruction:
        jsr asm_lookup
        jcc bad_addressing
        sta ASM_OUTPUT
        ldx ASM_MODE
        lda asm_sizes,x
        sta ASM_SIZE
        cmp #1
        jeq @emit
        cpx #AM_REL
        beq @branch
        cmp #3
        beq @word
        cpx #AM_IMM
        bne @unsigned_byte
        lda ASM_OPERAND+3
        bpl @unsigned_byte
        lda ASM_OPERAND+1
        and ASM_OPERAND+2
        and ASM_OPERAND+3
        cmp #$ff
        jne range_error
        lda ASM_OPERAND
        jpl range_error
        bmi @low
@unsigned_byte:
        lda ASM_OPERAND+1
        ora ASM_OPERAND+2
        ora ASM_OPERAND+3
        jne range_error
        lda ASM_OPERAND
        jmp @low
@word:
        lda ASM_OPERAND+2
        ora ASM_OPERAND+3
        jne range_error
        lda ASM_OPERAND+1
        sta ASM_OUTPUT+2
        lda ASM_OPERAND
        jmp @low
@branch:
        lda ASM_OPERAND+2
        ora ASM_OPERAND+3
        jne range_error
        clc
        lda PC_VAR
        adc #2
        sta TEMP
        lda PC_VAR+1
        adc #0
        sta TEMP+1
        sec
        lda ASM_OPERAND
        sbc TEMP
        sta ASM_OUTPUT+1
        lda ASM_OPERAND+1
        sbc TEMP+1
        beq @positive
        cmp #$ff
        bne @bad_branch
        lda ASM_OUTPUT+1
        bmi @emit
        bpl @bad_branch
@positive:
        lda ASM_OUTPUT+1
        bpl @emit
@bad_branch:
        lda ASM_OPTIONS
        and #2
        jne range_error
        lda #0
@low:
        sta ASM_OUTPUT+1
@emit:
        jsr asm_require_end
        jmp asm_emit_inline

asm_sizes:
        .byte 1,1,2,2,2,2,3,3,3,3,2,2,2

asm_data:
        jsr raw_peek
        and #$df
        cmp #'S'
        beq @string
        cmp #'B'
        beq @byte
        cmp #'W'
        beq @word
        cmp #'D'
        jne bad_opcode
        lda #4
        bne @number
@byte:
        lda #1
        bne @number
@word:
        lda #2
@number:
        sta ASM_SIZE
        jsr advance
        jsr asm_numeric
        ldx #0
@copy:
        lda VALUE,x
        sta ASM_OUTPUT,x
        inx
        cpx ASM_SIZE
        bcc @copy
        ; Permit signed two's-complement values as well as unsigned width.
        cpx #4
        beq @emit
        lda VALUE+3
        bpl @extend_zero
        lda VALUE-1,x
        jpl range_error
        lda #$ff
        bne @verify
@extend_zero:
        lda #0
@verify:
        cmp VALUE,x
        jne range_error
        inx
        cpx #4
        bcc @verify
@emit:
        jsr asm_require_end
        jmp asm_emit_inline
@string:
        jsr advance
        jsr expression
        lda VT
        cmp #1
        jne type_error
        lda VALUE+2
        sta ASM_SIZE
        jsr asm_require_end
        lda ASM_SIZE
        jeq asm_finish
        lda VALUE
        sta ASM_STRING
        lda VALUE+1
        sta ASM_STRING+1
        jmp asm_emit

asm_emit_inline:
        lda #<ASM_OUTPUT
        sta ASM_STRING
        lda #>ASM_OUTPUT
        sta ASM_STRING+1
asm_emit:
        lda PC_VAR+2
        ora PC_VAR+3
        jne range_error
        lda PC_VAR
        sta LV_ADDR
        lda PC_VAR+1
        sta LV_ADDR+1
        jsr check_machine_range
        lda ASM_STRING
        sta SOURCE
        lda ASM_STRING+1
        sta SOURCE+1
        ldy #0
@write:
        lda (SOURCE),y
        sta (LV_ADDR),y
        iny
        cpy ASM_SIZE
        bcc @write
        lda ASM_CHECK_END
        sta PC_VAR
        lda ASM_CHECK_END+1
        sta PC_VAR+1
        lda ASM_OPTIONS
        and #1
        beq asm_finish
        lda LV_ADDR+1
        jsr asm_hex
        lda LV_ADDR
        jsr asm_hex
        ldy #0
@listing:
        lda #' '
        jsr OSWRCH
        lda (LV_ADDR),y
        jsr asm_hex
        iny
        cpy ASM_SIZE
        bcc @listing
        jsr OSNEWL
        jmp asm_finish

asm_hex:
        pha
        lsr a
        lsr a
        lsr a
        lsr a
        jsr @nibble
        pla
        and #15
@nibble:
        cmp #10
        bcc @decimal
        adc #6                      ; CMP left carry set.
@decimal:
        adc #'0'
        jmp OSWRCH

asm_finish:
        jsr asm_require_end
        jmp asm_step
asm_require_end:
        jsr peek
        jsr asm_end_token
        jcc syntax_error
        rts

asm_end_token:
        cmp #13
        beq @yes
        cmp #':'
        beq @yes
        cmp #']'
        beq @yes
        cmp #$5c
        beq @yes
        clc
        rts
@yes:
        sec
        rts

; The entire interval must lie within a single raw DIM allocation.
check_machine_range:
        clc
        lda LV_ADDR
        adc ASM_SIZE
        sta ASM_CHECK_END
        lda LV_ADDR+1
        adc #0
        jcs range_error
        sta ASM_CHECK_END+1
        ldx #0
@block:
        lda BLOCK_HI,x
        beq @fail
        cmp LV_ADDR+1
        bcc @check_end
        bne @next
        lda BLOCK_LO,x
        cmp LV_ADDR
        bcc @check_end
        bne @next
@check_end:
        lda ASM_CHECK_END+1
        cmp BLOCK_END_HI,x
        bcc @ok
        bne @next
        lda ASM_CHECK_END
        cmp BLOCK_END_LO,x
        bcc @ok
        beq @ok
@next:
        inx
        cpx #BLOCK_COUNT
        bcc @block
@fail:
        jmp range_error
@ok:
        rts

statement_call:
        jsr expression
        jsr number_only
        lda VALUE+2
        ora VALUE+3
        jne range_error
        lda VALUE
        sta LV_ADDR
        lda VALUE+1
        sta LV_ADDR+1
        lda #1
        sta ASM_SIZE
        jsr check_machine_range
        jsr require_statement_end
        jsr assembly_call
        cld
        jmp resume_after_oscli
assembly_call:
        lda A_VAR
        ldx X_VAR
        ldy Y_VAR
        jmp (LV_ADDR)

bad_opcode:
        lda #<opcode_message
        ldx #>opcode_message
        jmp fail
bad_addressing:
        lda #<addressing_message
        ldx #>addressing_message
        jmp fail
undefined_label:
        lda #<label_message
        ldx #>label_message
        jmp fail
opcode_message: .asciiz "Bad opcode"
addressing_message: .asciiz "Bad addressing mode"
label_message: .asciiz "Undefined assembler label"

.include "basic-opcodes.inc"
