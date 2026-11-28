; Control positions use a separate bounded guest stack. Expression nesting
; uses the 6502 stack and preserves its caller's text and tagged operands.

CTRL_FOR = 1
CTRL_GOSUB = 2
CTRL_PROC = 3

.macro push_cursor
        lda P
        pha
        lda P+1
        pha
        lda LIMIT
        pha
        lda LIMIT+1
        pha
.endmacro

.macro pop_cursor
        pla
        sta LIMIT+1
        pla
        sta LIMIT
        pla
        sta P+1
        pla
        sta P
.endmacro


statement_assign:
        jsr parse_lvalue
        push_lvalue
        lda #'='
        jsr expect
        jsr expression
        pop_lvalue
        jsr store_lvalue
        jmp finish_statement

statement_if:
        jsr expression
        jsr integer_value
        jsr peek
        cmp #$8c
        bne :+
        jsr advance
:       lda VALUE
        ora VALUE+1
        ora VALUE+2
        ora VALUE+3
        bne if_branch
        ldx #0
        stx LITERAL
@skip:
        jsr raw_peek
        cmp #13
        jeq next_record
        cmp #'"'
        bne @outside_quote
        lda LITERAL
        eor #1
        sta LITERAL
        jmp @advance
@outside_quote:
        ldy LITERAL
        bne @advance
        cmp #$f4
        jeq next_record
        cmp #$e7
        bne @maybe_else
        inx
        bne @advance
        jmp range_error
@maybe_else:
        cmp #$8b
        bne @advance
        cpx #0
        beq @else
        dex
@advance:
        jsr advance
        jmp @skip
@else:
        jsr advance
if_branch:
        jsr peek
        cmp #$8d
        beq statement_goto
        jmp execute

statement_goto:
        jsr read_line_number
        jsr seek_line
        jcc line_error
        jmp enter_scan_line

statement_gosub:
        jsr read_line_number
        lda #CTRL_GOSUB
        jsr push_control
        jsr seek_line
        jcc line_error
        jmp enter_scan_line

enter_scan_line:
        lda #1
        sta RUNNING
        lda SCAN
        sta LINE
        lda SCAN+1
        sta LINE+1
        jmp start_line

statement_return:
        ldx CTRL_DEPTH
        jeq syntax_error
        dex
        lda CTRL_KIND,x
        cmp #CTRL_GOSUB
        jne syntax_error
        jsr pop_control
        jmp finish_statement

push_control:
        ldx CTRL_DEPTH
        cpx #MAX_CTRL
        jcs workspace_error
        ldy RUNNING
        jeq unsupported_error
        sta CTRL_KIND,x
store_control_position:
        lda P
        sta CTRL_P_LO,x
        lda P+1
        sta CTRL_P_HI,x
        lda LINE
        sta CTRL_LINE_LO,x
        lda LINE+1
        sta CTRL_LINE_HI,x
        inc CTRL_DEPTH
        rts

pop_control:
        stx CTRL_DEPTH
restore_control_position:
        lda CTRL_P_LO,x
        sta P
        lda CTRL_P_HI,x
        sta P+1
        lda CTRL_LINE_LO,x
        sta LINE
        lda CTRL_LINE_HI,x
        sta LINE+1
        jmp line_bounds

statement_for:
        jsr parse_variable
        txa
        pha
        lda #'='
        jsr expect
        jsr expression
        jsr number_only
        pla
        tax
        jsr store_variable
        txa
        pha
        lda #$b8                     ; TO
        jsr expect
        jsr expression
        jsr number_only
        lda #CTRL_FOR
        jsr push_control
        pla
        sta CTRL_SLOT,x
        lda VALUE
        sta CTRL_BOUND0,x
        lda VALUE+1
        sta CTRL_BOUND1,x
        lda VALUE+2
        sta CTRL_BOUND2,x
        lda VALUE+3
        sta CTRL_BOUND3,x
        jsr peek
        cmp #$88                     ; STEP
        bne @default_step
        jsr advance
        jsr expression
        jsr number_only
        jmp @step
@default_step:
        jsr zero_value
        inc VALUE
@step:
        ldx CTRL_DEPTH
        dex
        lda VALUE
        sta CTRL_STEP0,x
        lda VALUE+1
        sta CTRL_STEP1,x
        lda VALUE+2
        sta CTRL_STEP2,x
        lda VALUE+3
        sta CTRL_STEP3,x
        dec CTRL_DEPTH
        jsr store_control_position
        jmp finish_statement

statement_next:
        ldx CTRL_DEPTH
        jeq syntax_error
        dex
        lda CTRL_KIND,x
        cmp #CTRL_FOR
        jne syntax_error
        jsr peek
        jsr is_letter
        bcc @increment
        jsr parse_variable
        txa
        ldx CTRL_DEPTH
        dex
        cmp CTRL_SLOT,x
        jne syntax_error
@increment:
        ldx CTRL_DEPTH
        dex
        lda CTRL_SLOT,x
        tax
        jsr load_variable
        jsr number_only
        .repeat 4, byte
                lda VALUE+byte
                sta LEFT+byte
        .endrepeat
        ldx CTRL_DEPTH
        dex
        lda CTRL_STEP0,x
        sta VALUE
        lda CTRL_STEP1,x
        sta VALUE+1
        lda CTRL_STEP2,x
        sta VALUE+2
        lda CTRL_STEP3,x
        sta VALUE+3
        jsr add_values
        lda CTRL_SLOT,x
        tax
        jsr store_variable
        jsr compare_loop_limit
        bcc @repeat
        dec CTRL_DEPTH
        jmp finish_statement
@repeat:
        ldx CTRL_DEPTH
        dex
        jsr restore_control_position
        jmp finish_statement

; Carry set when the loop counter has passed its end in the step's direction.
compare_loop_limit:
        ldx CTRL_DEPTH
        dex
        lda CTRL_BOUND0,x
        sta LEFT
        lda CTRL_BOUND1,x
        sta LEFT+1
        lda CTRL_BOUND2,x
        sta LEFT+2
        lda CTRL_BOUND3,x
        sta LEFT+3
        lda CTRL_SLOT,x
        tax
        jsr load_variable
        lda #0
        sta LT
        jsr compare_values
        beq @continue
        ldx CTRL_DEPTH
        dex
        eor CTRL_STEP3,x
        bpl @continue
        sec
        rts
@continue:
        clc
        rts

; Resolve the first matching DEF FN/PROC in sorted records, with no host
; indexes and with each examined name bounded by its record.
find_definition:
        jsr validate_program
        jsr initial_scan
@record:
        bit $ff
        jmi escape_error
        ldy #1
        lda (SCAN),y
        cmp #$ff
        jeq definition_error
        ldy #3
        lda (SCAN),y
        sta RECORD_LEN
        ldy #4
        jsr definition_nonspace
        cmp #$dd                     ; DEF
        bne @next
        iny
        jsr definition_nonspace
        cmp MATCH_TYPE
        bne @next
        iny
        sty TWORD
        ldx #0
@name:
        cpy RECORD_LEN
        bcs @next
        stx TEMP
        lda (SCAN),y
        ldy TEMP
        cmp (NAMEPTR),y
        bne @next
        inx
        ldy TWORD
        iny
        sty TWORD
        cpx NAME_LEN
        bne @name
        cpy RECORD_LEN
        beq @found
        lda (SCAN),y
        jsr is_identifier
        bcs @next
@found:
        tya
        clc
        adc SCAN
        sta P
        lda SCAN+1
        adc #0
        sta P+1
        clc
        lda RECORD_LEN
        adc SCAN
        sta LIMIT
        lda SCAN+1
        adc #0
        sta LIMIT+1
        rts
@next:
        jsr next_scan
        jmp @record

definition_nonspace:
        cpy RECORD_LEN
        bcs @end
        lda (SCAN),y
        cmp #' '
        bne @done
        iny
        bne definition_nonspace
@end:
        lda #13
@done:
        rts

definition_error:
        lda #<definition_message
        ldx #>definition_message
        jmp fail
definition_message: .asciiz "No such definition"

; Call syntax supports zero or one integer parameter. Save the caller's
; identifier before evaluating an argument, since an argument can call FN.
call_name_and_argument:
        jsr parse_identifier
        lda NAMEPTR
        pha
        lda NAMEPTR+1
        pha
        lda NAME_LEN
        pha
        jsr peek
        cmp #'('
        bne @no_argument
        jsr advance
        jsr expression
        jsr number_only
        lda #')'
        jsr expect
        .repeat 4, byte
                lda VALUE+byte
                sta FN_ARGUMENT+byte
        .endrepeat
        lda #1
        bne @restore_name
@no_argument:
        lda #0
@restore_name:
        sta FORMAL
        pla
        sta NAME_LEN
        pla
        sta NAMEPTR+1
        pla
        sta NAMEPTR
        rts

parse_formal:
        jsr peek
        cmp #'('
        bne @no_formal
        lda FORMAL
        jeq syntax_error
        jsr advance
        jsr parse_variable
        lda VAR_TYPES,x
        cmp #1
        jeq unsupported_error
        lda #')'
        jsr expect
        rts
@no_formal:
        lda FORMAL
        jne syntax_error
        ldx #$ff
        rts

statement_proc:
        jsr call_name_and_argument
        lda #CTRL_PROC
        jsr push_control
        lda #$f2
        sta MATCH_TYPE
        jsr find_definition
        lda SCAN
        sta LINE
        lda SCAN+1
        sta LINE+1
        jsr line_bounds
        jsr parse_formal
        txa
        ldy CTRL_DEPTH
        dey
        sta CTRL_SLOT,y
        bmi @execute
        jsr load_variable
        ldy CTRL_DEPTH
        dey
        lda VALUE
        sta CTRL_BOUND0,y
        lda VALUE+1
        sta CTRL_BOUND1,y
        lda VALUE+2
        sta CTRL_BOUND2,y
        lda VALUE+3
        sta CTRL_BOUND3,y
        lda VT
        sta CTRL_STEP0,y
        lda VALUE_EXP
        sta CTRL_STEP1,y
        jsr assign_argument
@execute:
        jmp finish_statement

assign_argument:
        lda #0
        sta VT
        .repeat 4, byte
                lda FN_ARGUMENT+byte
                sta VALUE+byte
        .endrepeat
        jmp store_variable

statement_endproc:
        ldx CTRL_DEPTH
        jeq syntax_error
        dex
        lda CTRL_KIND,x
        cmp #CTRL_PROC
        jne syntax_error
        lda CTRL_SLOT,x
        bmi @return
        tay
        lda CTRL_BOUND0,x
        sta VALUE
        lda CTRL_BOUND1,x
        sta VALUE+1
        lda CTRL_BOUND2,x
        sta VALUE+2
        lda CTRL_BOUND3,x
        sta VALUE+3
        lda CTRL_STEP0,x
        sta VT
        lda CTRL_STEP1,x
        sta VALUE_EXP
        tya
        tax
        jsr store_variable
@return:
        ldx CTRL_DEPTH
        dex
        jsr pop_control
        jmp finish_statement

invoke_function:
        jsr advance
        jsr call_name_and_argument
        push_cursor
        lda #$a4
        sta MATCH_TYPE
        jsr find_definition
        jsr parse_formal
        txa
        bmi @mark
        jsr load_variable
        save_value
        jsr assign_argument
        txa
@mark:
        pha
@body:
        lda #'='
        jsr expect
        jsr expression
        jsr number_only
        jsr peek
        cmp #13
        jne syntax_error
        ; A zero-argument frame has no saved scalar.
        pla
        bmi @resume
        tax
        .repeat 4, byte
                lda VALUE+byte
                sta FN_CONTEXT+byte
        .endrepeat
        pop_value
        jsr store_variable
        .repeat 4, byte
                lda FN_CONTEXT+byte
                sta VALUE+byte
        .endrepeat
        lda #0
        sta VT
        sta VALUE_EXP
@resume:
        pop_cursor
        rts

statement_input:
        lda #0
        sta INPUT_MORE
        lda #1
        sta INPUT_QUESTION
        jsr peek
        cmp #'"'
        bne @variable
        jsr string_literal
        jsr print_value
        jsr peek
        cmp #','
        beq @separator
        pha
        lda #0
        sta INPUT_QUESTION
        pla
        cmp #';'
        bne @variable
@separator:
        jsr advance
@variable:
        jsr parse_lvalue
        push_lvalue
        lda INPUT_MORE
        bne @input_ready
        lda INPUT_QUESTION
        beq @read
        lda #'?'
        jsr OSWRCH
@read:
        lda #<INPUT
        ldx #>INPUT
        jsr read_console_line
        sta INPUT_LEN
        lda #0
        sta INPUT_POS
@input_ready:
        push_cursor
        lda INPUT_POS
        sta P
        lda #>INPUT
        sta P+1
        sta LIMIT+1
        lda INPUT_LEN
        sta LIMIT
        tsx
        lda $0106,x                 ; Lvalue type under the saved cursor and slot.
        cmp #1
        beq @string
        jsr peek
        cmp #13
        jeq syntax_error
        jsr expression
        jsr numeric_only
        jmp @tail
@string:
        jsr read_string_value
@tail:
        lda #0
        sta INPUT_MORE
        jsr peek
        cmp #13
        beq @store
        cmp #','
        jne syntax_error
        jsr advance
        lda P
        sta INPUT_POS
        inc INPUT_MORE
@store:
        pop_cursor
        pop_lvalue
        jsr store_lvalue
        jsr peek
        cmp #','
        jne finish_statement
        jsr advance
        jmp @variable

; Read a quoted or bare string to a comma/end, trimming trailing spaces
; from the bare form as in the supported INPUT and DATA subset.
read_string_value:
        jsr peek
        cmp #'"'
        jeq string_literal
        lda P
        sta VALUE
        lda P+1
        sta VALUE+1
        lda #0
        sta VALUE+2
        sta VALUE+3
        tax
@character:
        jsr raw_peek
        cmp #','
        beq @done
        cmp #13
        beq @done
        inx
        cpx #MAX_STRING+1
        jcs range_error
        cmp #' '
        beq :+
        stx VALUE+2
:       jsr advance
        jmp @character
@done:
        lda #1
        sta VT
        rts

statement_restore:
        jsr peek
        cmp #13
        beq @initial
        cmp #':'
        beq @initial
        cmp #$8b
        beq @initial
        jsr read_line_number
        jsr seek_line
        jmp @set
@initial:
        jsr initial_scan
@set:
        lda SCAN
        sta READ_SCAN
        lda SCAN+1
        sta READ_SCAN+1
        lda #0
        sta READ_LIMIT+1
        jmp finish_statement

statement_read:
        lda RUNNING
        bne :+
        jsr validate_program
:       jsr parse_lvalue
        push_lvalue
        push_cursor
        jsr next_data
        ; Read the saved variable index below the four-byte cursor.
        tsx
        lda $0106,x                 ; Lvalue type under the saved cursor and slot.
        cmp #1
        beq @string
        jsr expression
        jsr numeric_only
        jmp @next
@string:
        jsr read_string_value
@next:
        jsr peek
        cmp #','
        beq @more_data
        cmp #13
        jne syntax_error
        lda #0
        sta READ_LIMIT+1
        jmp @store
@more_data:
        jsr advance
        lda P
        sta READ_P
        lda P+1
        sta READ_P+1
@store:
        pop_cursor
        pop_lvalue
        jsr store_lvalue
        jsr peek
        cmp #','
        jne finish_statement
        jsr advance
        jmp statement_read

next_data:
        lda READ_LIMIT+1
        bne @active
        lda READ_SCAN
        sta SCAN
        lda READ_SCAN+1
        sta SCAN+1
@record:
        bit $ff
        jmi escape_error
        ldy #1
        lda (SCAN),y
        cmp #$ff
        beq @exhausted
        ldy #3
        lda (SCAN),y
        sta RECORD_LEN
        ldy #4
        jsr definition_nonspace
        cmp #$dc
        beq @found
        jsr next_scan
        jmp @record
@found:
        iny
        tya
        clc
        adc SCAN
        sta READ_P
        lda SCAN+1
        adc #0
        sta READ_P+1
        jsr next_scan
        lda SCAN
        sta READ_SCAN
        sta READ_LIMIT
        lda SCAN+1
        sta READ_SCAN+1
        sta READ_LIMIT+1
@active:
        lda READ_P
        sta P
        lda READ_P+1
        sta P+1
        lda READ_LIMIT
        sta LIMIT
        lda READ_LIMIT+1
        sta LIMIT+1
        rts
@exhausted:
        lda #<data_message
        ldx #>data_message
        jmp fail
data_message: .asciiz "Out of DATA"
