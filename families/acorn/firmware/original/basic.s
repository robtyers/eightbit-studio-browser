; Original bounded BBC BASIC II interpreter. The token values and record
; representation are public facts documented in the BBC BASIC ROM User Guide.
.setcpu "6502"
.include "basic-mos-contract.inc"
.macro jeq target
        bne :+
        jmp target
:
.endmacro
.macro jne target
        beq :+
        jmp target
:
.endmacro
.macro jcc target
        bcs :+
        jmp target
:
.endmacro
.macro jcs target
        bcc :+
        jmp target
:
.endmacro
.macro jmi target
        bpl :+
        jmp target
:
.endmacro
.macro jvs target
        bvc :+
        jmp target
:
.endmacro
.macro jpl target
        bmi :+
        jmp target
:
.endmacro

.export basic_entry
.import dfs_load_basic

OSNEWL = $ffe7
OSWRCH = $ffee
OSWORD = $fff1
OSBYTE = $fff4
OSCLI = $fff7

P = $60
LIMIT = $62
LINE = $64
NEXTLINE = $66
PROGRAM_END = $68
SCAN = $6a
NUMBER = $6c
VALUE = $6e
LEFT = $72
NAMEPTR = $76
TEMP = $78
SOURCE = $7a
DEST = $7c
COUNT = $7e
VAR_OFFSET = $80
VT = $81
LT = $82
WIDTH = $83
STACK_BASE = $84
RUNNING = $85
EX_DEPTH = $86
CTRL_DEPTH = $87
FN_DEPTH = $88
LINE_SIZE = $89
SLOT = $8a
NAME_LEN = $8b
NAME_KIND = $8c
TARGET = $8d
PRINT_SEP = $91
TINDEX = $92
TWORD = $93
TLEN = $94
TPOS = $95
LITERAL = $96
OP = $97
DIGIT = $98
SIGN = $99
ITER = $9a
REM32 = $9b
PRODUCT = $9f
PRODUCT_HI = $a3
T_IN_LEN = $a8
T_OUT_LEN = $a9
CANDIDATE = $ac
RECORD_LEN = $ae
TYPE_TMP = $af
MATH_INDEX = $b0
READ_SCAN = $b1
READ_P = $b3
READ_LIMIT = $b5
INPUT_LEN = $b7
BASIC_MAGIC = $b8
FORMAL = $c2
MATCH_TYPE = $c3
EDIT_TO = $c6
EDIT_FROM = $c8
EDIT_END = $ca
T_REFS = $cc
T_INIT = $cd
T_BEST = $ce
T_KIND = $cf
COMPARE = $d0
FN_ARGUMENT = $d1

RAW = $0800
TOKENS = $0900
VAR_NAMES = $0a00
VAR_NUMBERS = $1500
VAR_LENGTHS = $0b40
STRINGS = $0c00
LINE_ARGS = $1000
FILENAME = $1010
INPUT = $1100
CTRL_KIND = $1200
CTRL_P_LO = $1210
CTRL_P_HI = $1220
CTRL_LINE_LO = $1230
CTRL_LINE_HI = $1240
CTRL_SLOT = $1250
CTRL_BOUND0 = $1260
CTRL_BOUND1 = $1270
CTRL_BOUND2 = $1280
CTRL_BOUND3 = $1290
CTRL_STEP0 = $12a0
CTRL_STEP1 = $12b0
CTRL_STEP2 = $12c0
CTRL_STEP3 = $12d0
FN_CONTEXT = $1300
NUM_SCRATCH = $1400
MAX_VARS = 16
RESIDENT_VARS = 26
UNARY_DEPTH = $d5
INPUT_MORE = $d6
INPUT_POS = $d7
INPUT_QUESTION = $d8
ERROR_TEXT = $d9
REAL = 2
VALUE_EXP = $db
LEFT_EXP = $dc
LV_ADDR = $dd
LV_KIND = $df
MAX_LINE = 246
MAX_STRING = 63
MAX_CTRL = 16
PAGE_ADDR = $1900
HIMEM_ADDR = $3000

.segment "BASIC"

basic_entry:
        tsx
        stx STACK_BASE
        cld
        lda BASIC_MAGIC
        cmp #$b2
        bne @initialise
        lda BASIC_MAGIC+1
        cmp #$4d
        bne @initialise
        lda PROGRAM_END+1
        cmp #>PAGE_ADDR
        bcc @initialise
        cmp #>HIMEM_ADDR
        bcc @startup
        bne @initialise
        lda PROGRAM_END
        beq @startup
@initialise:
        jsr empty_program
        ldx #RESIDENT_VARS*4-1
        lda #0
@clear_resident:
        sta VAR_NUMBERS+MAX_VARS*4,x
        dex
        bpl @clear_resident
@startup:
        jsr clear_values
        jsr reset_data_cursor
        lda #<banner
        ldx #>banner
        jsr print_message
        jsr OSNEWL

prompt:
        ldx STACK_BASE
        txs
        lda #0
        sta RUNNING
        sta EX_DEPTH
        sta UNARY_DEPTH
        sta CTRL_DEPTH
        sta FN_DEPTH
        sta ASM_ACTIVE
        sta ASM_EXPR
        lda #'>'
        jsr OSWRCH
        lda #<RAW
        ldx #>RAW
        jsr read_console_line
        sta T_IN_LEN
        lda #<RAW
        sta P
        sta SOURCE
        lda #>RAW
        sta P+1
        sta SOURCE+1
        lda T_IN_LEN
        sta LIMIT
        lda #>RAW
        sta LIMIT+1
        jsr peek
        cmp #'0'
        bcc @immediate
        cmp #'9'+1
        bcs @immediate
        jsr integer_literal
        jsr check_line_number
        lda VALUE
        sta TARGET
        lda VALUE+1
        sta TARGET+1
        jsr skip_spaces
        lda P
        sta SOURCE
        jsr tokenise_input
        jsr edit_line
        jsr reset_heap
        jsr reset_data_cursor
        jmp prompt
@immediate:
        jsr tokenise_input
        lda #<TOKENS
        sta P
        lda #>TOKENS
        sta P+1
        lda T_OUT_LEN
        sta LIMIT
        lda #>TOKENS
        sta LIMIT+1
        jmp execute

; A/X select a 256-byte buffer. OSWORD 0 returns Y=length; Escape sets carry.
read_console_line:
        sta LINE_ARGS
        stx LINE_ARGS+1
        lda #MAX_LINE
        sta LINE_ARGS+2
        lda #32
        sta LINE_ARGS+3
        lda #126
        sta LINE_ARGS+4
        lda #0
        ldx #<LINE_ARGS
        ldy #>LINE_ARGS
        jsr OSWORD
        jcs escape_error
        tya
        rts

empty_program:
        lda #13
        sta PAGE_ADDR
        lda #$ff
        sta PAGE_ADDR+1
        lda #<(PAGE_ADDR+2)
        sta PROGRAM_END
        lda #>(PAGE_ADDR+2)
        sta PROGRAM_END+1
        lda #$b2
        sta BASIC_MAGIC
        lda #$4d
        sta BASIC_MAGIC+1
        rts

clear_values:
        lda #0
        ldx #0
@clear_name:
        sta VAR_NAMES,x
        inx
        bne @clear_name
        jmp reset_heap

; Return the next non-space token, or a synthetic CR at the exclusive bound.
peek:
        jsr raw_peek
        cmp #' '
        beq skip_one_space
        rts
skip_one_space:
        jsr advance
        jmp peek
skip_spaces:
        jmp peek

raw_peek:
        lda P+1
        cmp LIMIT+1
        bcc @read
        bne @end
        lda P
        cmp LIMIT
        bcs @end
@read:
        ldy #0
        lda (P),y
        rts
@end:
        lda #13
        rts

advance:
        inc P
        bne @done
        inc P+1
@done:
        rts

take:
        jsr peek
        pha
        jsr advance
        pla
        rts

expect:
        pha
        jsr take
        sta TYPE_TMP
        pla
        cmp TYPE_TMP
        jne syntax_error
        rts

start_program:
        jsr validate_program
        jsr clear_values
        lda #0
        sta CTRL_DEPTH
        sta FN_DEPTH
        jsr reset_data_cursor
        lda #>PAGE_ADDR
        sta LINE+1
        lda #<PAGE_ADDR
        sta LINE
        lda #1
        sta RUNNING
        jmp start_line

reset_data_cursor:
        lda #0
        sta READ_LIMIT+1
        lda #<PAGE_ADDR
        sta READ_SCAN
        lda #>PAGE_ADDR
        sta READ_SCAN+1
        rts

start_line:
        jsr line_bounds
        jcs prompt
        clc
        lda LINE
        adc #4
        sta P
        lda LINE+1
        adc #0
        sta P+1
        jmp execute

; LINE identifies a validated record on entry. Carry set at the end sentinel.
line_bounds:
        ldy #1
        lda (LINE),y
        cmp #$ff
        beq @end
        ldy #3
        clc
        lda (LINE),y
        adc LINE
        sta NEXTLINE
        sta LIMIT
        lda LINE+1
        adc #0
        sta NEXTLINE+1
        sta LIMIT+1
        clc
        rts
@end:
        sec
        rts

next_record:
        lda RUNNING
        jeq prompt
        lda NEXTLINE
        sta LINE
        lda NEXTLINE+1
        sta LINE+1
        jmp start_line

execute:
        bit $ff
        jmi escape_error
        lda ASM_ACTIVE
        jne asm_step
        jsr take
        cmp #13
        jeq next_record
        cmp #':'
        beq execute
        cmp #'*'
        jeq statement_star
        cmp #'['
        jeq asm_begin
        cmp #$8b                     ; ELSE after the true branch
        jeq next_record
        cmp #$c8                     ; LOAD
        jeq statement_load
        cmp #$c9                     ; LIST
        jeq statement_list
        cmp #$ca                     ; NEW
        jeq statement_new
        cmp #$cd                     ; SAVE
        jeq statement_save
        cmp #$d4                     ; SOUND
        jeq statement_sound
        cmp #$d6                     ; CALL
        jeq statement_call
        cmp #$d7                     ; CHAIN
        jeq statement_chain
        cmp #$d8                     ; CLEAR
        jeq statement_clear
        cmp #$da                     ; CLG
        jeq statement_clg
        cmp #$db                     ; CLS
        jeq statement_cls
        cmp #$dc                     ; DATA
        jeq next_record
        cmp #$dd                     ; DEF
        jeq next_record
        cmp #$de                     ; DIM
        jeq statement_dim
        cmp #$df                     ; DRAW
        jeq statement_draw
        cmp #$e0                     ; END
        jeq prompt
        cmp #$e1                     ; ENDPROC
        jeq statement_endproc
        cmp #$e3                     ; FOR
        jeq statement_for
        cmp #$e4                     ; GOSUB
        jeq statement_gosub
        cmp #$e5                     ; GOTO
        jeq statement_goto
        cmp #$e7                     ; IF
        jeq statement_if
        cmp #$e8                     ; INPUT
        jeq statement_input
        cmp #$e9                     ; LET
        jeq statement_assign
        cmp #$eb                     ; MODE
        jeq statement_mode
        cmp #$ec                     ; MOVE
        jeq statement_move
        cmp #$ed                     ; NEXT
        jeq statement_next
        cmp #$ef                     ; VDU
        jeq statement_vdu
        cmp #$f0                     ; PLOT
        jeq statement_plot
        cmp #$f1                     ; PRINT
        jeq statement_print
        cmp #$f2                     ; PROC
        jeq statement_proc
        cmp #$f3                     ; READ
        jeq statement_read
        cmp #$f4                     ; REM
        jeq next_record
        cmp #$f7                     ; RESTORE
        jeq statement_restore
        cmp #$f8                     ; RETURN
        jeq statement_return
        cmp #$f9                     ; RUN
        jeq statement_run
        cmp #$fa                     ; STOP
        jeq prompt
        cmp #$ff                     ; OSCLI
        jeq statement_oscli
        cmp #$80
        jcs unsupported_error
        cmp #'_'
        beq @assignment
        and #$df
        cmp #'A'
        jcc syntax_error
        cmp #'Z'+1
        jcs syntax_error
@assignment:
        lda P
        bne :+
        dec P+1
:       dec P
        jmp statement_assign

finish_statement:
        jsr peek
        cmp #13
        jeq next_record
        cmp #':'
        jeq execute
        cmp #$8b
        jeq next_record
        jmp syntax_error

statement_chain:
        jsr expression
        lda VT
        cmp #1
        jne type_error
        jsr filename_from_value
        ldx #<FILENAME
        ldy #>FILENAME
        jsr dfs_load_basic
        jcs disc_error
        stx PROGRAM_END
        sty PROGRAM_END+1
        jmp start_program

filename_from_value:
        lda VALUE+2
        jeq syntax_error
        ldy #0
@copy:
        lda (VALUE),y
        sta FILENAME,y
        iny
        cpy VALUE+2
        bcc @copy
        lda #13
        sta FILENAME,y
        rts

statement_star:
        ldx #0
@copy:
        jsr raw_peek
        sta FILENAME,x
        cmp #13
        beq @call
        jsr advance
        inx
        bne @copy
        jmp range_error
@call:
        ldx #<FILENAME
        ldy #>FILENAME
        jsr OSCLI
        jcs disc_error
        jmp resume_after_oscli

statement_oscli:
        jsr expression
        lda VT
        cmp #1
        jne type_error
        jsr filename_from_value
        ldx #<FILENAME
        ldy #>FILENAME
        jsr OSCLI
        jcs disc_error
resume_after_oscli:
        ; An immediate *RUN may use PAGE for machine code. Defer the
        ; check until the prompt next asks to interpret programme bytes.
        lda RUNNING
        jeq finish_statement
        jsr validate_program
        jsr initial_scan
@find_active_line:
        lda SCAN+1
        cmp LINE+1
        bcc @next
        jne corrupt_error
        lda SCAN
        cmp LINE
        bcc @next
        jne corrupt_error
        lda LIMIT
        pha
        lda LIMIT+1
        pha
        jsr line_bounds
        jcs corrupt_error
        pla
        cmp LIMIT+1
        jne corrupt_error
        pla
        cmp LIMIT
        jne corrupt_error
        jmp finish_statement
@next:
        jsr next_scan
        jmp @find_active_line

statement_run:
        jsr require_statement_end
        jmp start_program

statement_clear:
        jsr require_statement_end
        jsr clear_values
        jmp finish_statement

statement_new:
        jsr require_statement_end
        jsr empty_program
        jsr clear_values
        jsr reset_data_cursor
        jmp prompt

require_statement_end:
        jsr peek
        cmp #13
        beq @end
        cmp #':'
        beq @end
        cmp #$8b
        jne syntax_error
@end:
        rts

statement_print:
        lda #0
        sta PRINT_SEP
@item:
        jsr peek
        cmp #13
        beq @end
        cmp #':'
        beq @end
        cmp #$8b
        beq @end
        cmp #';'
        beq @semicolon
        cmp #','
        beq @comma
        jsr expression
        jsr print_value
        lda #0
        sta PRINT_SEP
        jmp @item
@comma:
        lda #' '
        jsr OSWRCH
@semicolon:
        jsr advance
        lda #1
        sta PRINT_SEP
        jmp @item
@end:
        lda PRINT_SEP
        bne :+
        jsr OSNEWL
:       jmp finish_statement

print_value:
        lda VT
        cmp #REAL
        jeq print_real
        cmp #1
        beq @string
        jmp print_integer
@string:
        ldy #0
@char:
        cpy VALUE+2
        beq @done
        lda (VALUE),y
        jsr OSWRCH
        iny
        bne @char
@done:
        rts

print_message:
        sta TEMP
        stx TEMP+1
        ldy #0
@char:
        lda (TEMP),y
        beq @done
        jsr OSWRCH
        iny
        bne @char
@done:
        rts

escape_error:
        lda #126
        jsr OSBYTE
        lda #<escape_message
        ldx #>escape_message
        jmp fail
syntax_error:
        lda #<syntax_message
        ldx #>syntax_message
        jmp fail
range_error:
        lda #<range_message
        ldx #>range_message
        jmp fail
type_error:
        lda #<type_message
        ldx #>type_message
        jmp fail
overflow_error:
        lda #<overflow_message
        ldx #>overflow_message
        jmp fail
workspace_error:
        lda #<workspace_message
        ldx #>workspace_message
        jmp fail
line_error:
        lda #<line_message
        ldx #>line_message
        jmp fail
unsupported_error:
        lda #<unsupported_message
        ldx #>unsupported_message
        jmp fail
disc_error:
        lda #<disc_message
        ldx #>disc_message
        jmp fail
corrupt_error:
        lda #<corrupt_message
        ldx #>corrupt_message
        jmp fail
division_error:
        lda #<division_message
        ldx #>division_message

fail:
        sta ERROR_TEXT
        stx ERROR_TEXT+1
        ldx STACK_BASE
        txs
        jsr OSNEWL
        lda ERROR_TEXT
        ldx ERROR_TEXT+1
        jsr print_message
        lda RUNNING
        beq @end
        ldy #1
        lda (LINE),y
        sta VALUE+1
        iny
        lda (LINE),y
        sta VALUE
        lda #0
        sta VALUE+2
        sta VALUE+3
        lda #<line_suffix
        ldx #>line_suffix
        jsr print_message
        jsr print_integer
@end:
        jsr OSNEWL
        jmp prompt

banner: .asciiz "BASIC II"
escape_message: .asciiz "Escape"
syntax_message: .asciiz "Syntax error"
range_message: .asciiz "Out of range"
type_message: .asciiz "Type mismatch"
overflow_message: .asciiz "Number too big"
workspace_message: .asciiz "No room"
line_message: .asciiz "No such line"
unsupported_message: .asciiz "Unsupported BASIC operation"
disc_message: .asciiz "Filing error"
corrupt_message: .asciiz "Bad BASIC programme"
division_message: .asciiz "Division by zero"
line_suffix: .asciiz " at line "

.include "basic-expression.inc"
.include "basic-real.inc"
.include "basic-program.inc"
.include "basic-arrays.inc"
.include "basic-statements.inc"
.include "basic-assembler.inc"
.include "basic-services.inc"

; Read-only original debugger descriptor in existing sideways ROM padding.
; A debugger can observe these addresses without changing execution or RAM.
.segment "BASICDBG"
        .byte "BBCD", 1, 0
        .word execute, prompt
        .byte P, LIMIT, LINE, RUNNING, 0, 0
