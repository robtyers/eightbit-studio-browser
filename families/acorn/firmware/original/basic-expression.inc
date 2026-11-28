; Tagged values use four bytes for signed integers, or pointer and length for
; strings. The fixed scalar store does not allocate guest heap objects.

VAR_TYPES = $0b50

.macro save_value
        lda VT
        pha
        lda VALUE
        pha
        lda VALUE+1
        pha
        lda VALUE+2
        pha
        lda VALUE+3
        pha
        lda VALUE_EXP
        pha
.endmacro

.macro pop_left
        pla
        sta LEFT_EXP
        pla
        sta LEFT+3
        pla
        sta LEFT+2
        pla
        sta LEFT+1
        pla
        sta LEFT
        pla
        sta LT
.endmacro

.macro pop_value
        pla
        sta VALUE_EXP
        pla
        sta VALUE+3
        pla
        sta VALUE+2
        pla
        sta VALUE+1
        pla
        sta VALUE
        pla
        sta VT
.endmacro

expression:
        ; In addition to recursion depth, cap real stack use when several
        ; right-hand operands are outstanding at each parenthesis.
        tsx
        cpx #$40
        jcc workspace_error
        inc EX_DEPTH
        lda EX_DEPTH
        cmp #7
        jcs workspace_error
        jsr logical_or
        dec EX_DEPTH
        rts

logical_or:
        jsr logical_and
@next:
        jsr peek
        cmp #$82                     ; EOR
        beq @operator
        cmp #$84                     ; OR
        beq @operator
        rts
@operator:
        jsr take
        pha
        save_value
        jsr logical_and
        pop_left
        pla
        pha
        jsr both_integers
        pla
        cmp #$82
        beq @exclusive
        .repeat 4, byte
                lda LEFT+byte
                ora VALUE+byte
                sta VALUE+byte
        .endrepeat
        jmp @next
@exclusive:
        .repeat 4, byte
                lda LEFT+byte
                eor VALUE+byte
                sta VALUE+byte
        .endrepeat
        jmp @next

logical_and:
        jsr compare_expression
@next:
        jsr peek
        cmp #$80                     ; AND
        beq @operator
        rts
@operator:
        jsr advance
        save_value
        jsr compare_expression
        pop_left
        jsr both_integers
        .repeat 4, byte
                lda LEFT+byte
                and VALUE+byte
                sta VALUE+byte
        .endrepeat
        jmp @next

compare_expression:
        jsr sum_expression
        jsr peek
        cmp #'='
        beq @compare
        cmp #'<'
        beq @compare
        cmp #'>'
        beq @compare
        rts
@compare:
        jsr take
        sta COMPARE
        cmp #'='
        beq @rhs
        jsr peek
        cmp #'='
        bne @inequality
        jsr advance
        lda COMPARE
        ora #$80
        sta COMPARE
        bne @rhs
@inequality:
        cmp #'>'
        bne @rhs
        lda COMPARE
        cmp #'<'
        bne @rhs
        jsr advance
        lda #'!'
        sta COMPARE
@rhs:
        lda COMPARE
        pha
        save_value
        jsr sum_expression
        pop_left
        pla
        sta COMPARE
        jsr compare_values
        beq @equal
        bmi @less
        lda COMPARE
        and #$7f
        cmp #'>'
        beq @true
        cmp #'!'
        beq @true
        bne @false
@less:
        lda COMPARE
        and #$7f
        cmp #'<'
        beq @true
        cmp #'!'
        beq @true
        bne @false
@equal:
        lda COMPARE
        bmi @true
        cmp #'='
        beq @true
@false:
        lda #0
        beq @boolean
@true:
        lda #$ff
@boolean:
        sta VALUE
        sta VALUE+1
        sta VALUE+2
        sta VALUE+3
        lda #0
        sta VT
        rts

compare_values:
        lda LT
        cmp #1
        beq @string_pair
        lda VT
        cmp #1
        jeq type_error
        ora LT
        jne real_compare
        lda LEFT+3
        eor #$80
        sta TEMP
        lda VALUE+3
        eor #$80
        cmp TEMP
        bne @right_order
        ldx #2
@unsigned:
        lda VALUE,x
        cmp LEFT,x
        bne @right_order
        dex
        bpl @unsigned
        lda #0
        rts
@right_order:
        ; CMP compared right against left.
        bcs @less
        lda #1
        rts
@string_pair:
        lda VT
        cmp #1
        jne type_error
        ldy #0
@char:
        cpy LEFT+2
        beq @left_end
        cpy VALUE+2
        beq @greater
        lda (LEFT),y
        cmp (VALUE),y
        bcc @less
        bne @greater
        iny
        bne @char
@left_end:
        cpy VALUE+2
        bne @less
        lda #0
        rts
@greater:
        lda #1
        rts
@less:
        lda #$ff
        rts

sum_expression:
        jsr product_expression
@next:
        jsr peek
        cmp #'+'
        beq @op
        cmp #'-'
        beq @op
        rts
@op:
        jsr take
        pha
        save_value
        jsr product_expression
        pop_left
        pla
        sta OP
        jsr both_numbers
        lda LT
        ora VT
        bne @real
        lda OP
        cmp #'+'
        bne @subtract
        jsr add_values
        jmp @next
@subtract:
        jsr subtract_values
        jmp @next
@real:
        lda OP
        cmp #'+'
        bne @real_subtract
        jsr real_add
        jmp @next
@real_subtract:
        jsr real_subtract
        jmp @next

product_expression:
        jsr atom
@next:
        jsr peek
        cmp #'*'
        beq @op
        cmp #'/'
        beq @op
        cmp #$81
        beq @op
        cmp #$83
        beq @op
        rts
@op:
        jsr take
        pha
        save_value
        jsr atom
        pop_left
        pla
        sta OP
        jsr both_numbers
        lda OP
        cmp #'/'
        beq @real_divide
        cmp #'*'
        bne @integer_divide
        lda LT
        ora VT
        bne @real_product
        jsr multiply_values
        jmp @next
@real_product:
        jsr real_multiply
        jmp @next
@real_divide:
        jsr real_divide
        jmp @next
@integer_divide:
        jsr both_integers
        jsr divide_values
        jmp @next

atom:
        jsr peek
        cmp #'+'
        beq @prefix
        cmp #'-'
        beq @prefix
        cmp #$ac                     ; NOT
        beq @prefix
        jmp unsigned_atom
@prefix:
        inc UNARY_DEPTH
        ldx UNARY_DEPTH
        cpx #7
        jcs workspace_error
        pha
        jsr advance
        jsr atom
        jsr numeric_only
        pla
        dec UNARY_DEPTH
        cmp #'+'
        beq @done
        cmp #'-'
        beq @minus
        jsr integer_value
        .repeat 4, byte
                lda VALUE+byte
                eor #$ff
                sta VALUE+byte
        .endrepeat
@done:
        rts
@minus:
        lda VT
        cmp #REAL
        jeq real_negate
        jmp negate_value

unsigned_atom:
        jsr peek
        cmp #'"'
        jeq string_literal
        cmp #'&'
        jeq hex_literal
        cmp #'.'
        jeq decimal_literal
        cmp #$94                     ; ABS
        jeq numeric_absolute
        cmp #$a8                     ; INT
        jeq numeric_floor
        cmp #'('
        beq @parenthesis
        cmp #$a4
        jeq invoke_function
        cmp #$a3
        beq @false
        cmp #$b9
        beq @true
        cmp #'0'
        bcc @variable
        cmp #'9'+1
        jcc numeric_literal
@variable:
        jsr parse_lvalue
        jmp load_lvalue
@parenthesis:
        jsr advance
        jsr expression
        lda #')'
        jmp expect
@false:
        lda #0
        beq @boolean
@true:
        lda #$ff
@boolean:
        pha
        jsr advance
        pla
        sta VALUE
        sta VALUE+1
        sta VALUE+2
        sta VALUE+3
        lda #0
        sta VT
        rts

numeric_absolute:
        jsr guarded_function_atom
        jsr numeric_only
        lda VALUE+3
        bpl @done
        lda VT
        cmp #REAL
        jeq real_negate
        jmp negate_value
@done:
        rts

numeric_floor:
        jsr guarded_function_atom
        jsr numeric_only
        jmp real_floor

guarded_function_atom:
        tsx
        cpx #$40
        jcc workspace_error
        jsr advance
        jmp atom

numeric_only:
        lda VT
        cmp #1
        jeq type_error
        rts

integer_value:
        jsr numeric_only
        lda VT
        cmp #REAL
        jeq real_truncate
        rts

number_only:
        lda VT
        jne type_error
        rts

both_numbers:
        jsr numeric_only
        lda LT
        cmp #1
        jeq type_error
        rts

both_integers:
        jsr integer_value
        lda LT
        cmp #REAL
        bne @done
        save_value
        .repeat 4, byte
                lda LEFT+byte
                sta VALUE+byte
        .endrepeat
        lda LEFT_EXP
        sta VALUE_EXP
        lda #REAL
        sta VT
        jsr real_truncate
        jsr copy_value_left
        pop_value
@done:
        rts

zero_value:
        lda #0
        sta VT
        sta VALUE_EXP
        sta VALUE
        sta VALUE+1
        sta VALUE+2
        sta VALUE+3
        rts

integer_literal:
        jsr zero_value
@digit:
        jsr raw_peek
        sec
        sbc #'0'
        cmp #10
        bcs @done
        sta DIGIT
        ; (n * 2) + (n * 8) + digit, keeping the full signed range checked.
        ldx #3
@copy:
        lda VALUE,x
        sta LEFT,x
        dex
        bpl @copy
        jsr double_decimal
        jsr double_decimal
        jsr double_decimal
        asl LEFT
        rol LEFT+1
        rol LEFT+2
        rol LEFT+3
        jmi overflow_error
        jsr add_values
        clc
        lda VALUE
        adc DIGIT
        sta VALUE
        .repeat 3, byte
                lda VALUE+1+byte
                adc #0
                sta VALUE+1+byte
        .endrepeat
        lda VALUE+3
        jmi overflow_error
        jsr advance
        jmp @digit
@done:
        rts

double_decimal:
        asl VALUE
        rol VALUE+1
        rol VALUE+2
        rol VALUE+3
        jmi overflow_error
        rts

hex_literal:
        jsr advance
        jsr zero_value
        ldx #0
@digit:
        jsr raw_peek
        sec
        sbc #'0'
        cmp #10
        bcc @found
        jsr raw_peek
        and #$df
        sec
        sbc #'A'
        cmp #6
        bcs @done
        adc #10                     ; carry clear because A < 6
@found:
        sta DIGIT
        lda VALUE+3
        and #$f0
        jne overflow_error
        ldy #4
@shift:
        asl VALUE
        rol VALUE+1
        rol VALUE+2
        rol VALUE+3
        dey
        bne @shift
        lda VALUE
        ora DIGIT
        sta VALUE
        inx
        jsr advance
        jmp @digit
@done:
        cpx #0
        jeq syntax_error
        rts

string_literal:
        jsr advance
        lda P
        sta VALUE
        lda P+1
        sta VALUE+1
        lda #0
        sta VALUE+2
        sta VALUE+3
@char:
        jsr raw_peek
        cmp #'"'
        beq @end
        cmp #13
        jeq syntax_error
        inc VALUE+2
        lda VALUE+2
        cmp #MAX_STRING+1
        jcs range_error
        jsr advance
        jmp @char
@end:
        jsr advance
        lda #1
        sta VT
        rts

parse_variable:
        jsr typed_name
        jmp intern_variable

typed_name:
        jsr parse_identifier
        jsr raw_peek
        cmp #'$'
        beq @string
        cmp #'%'
        beq @explicit_integer
        rts
@string:
        inc NAME_KIND
        bne @suffix
@explicit_integer:
        lda #2
        sta NAME_KIND
@suffix:
        jmp advance

; The returned name points at the text; callers may compare or intern it.
parse_identifier:
        jsr peek
        jsr is_letter
        jcc syntax_error
        lda P
        sta NAMEPTR
        lda P+1
        sta NAMEPTR+1
        lda #0
        sta NAME_LEN
        sta NAME_KIND
@character:
        jsr raw_peek
        jsr is_identifier
        bcc @done
        inc NAME_LEN
        lda NAME_LEN
        cmp #16
        jcs range_error
        jsr advance
        jmp @character
@done:
        rts

is_letter:
        cmp #'_'
        beq @letter
        and #$df
        cmp #'A'
        bcc @reject
        cmp #'Z'+1
        bcs @reject
@letter:
        sec
        rts
@reject:
        clc
        rts

is_identifier:
        cmp #'0'
        bcc is_letter
        cmp #'9'+1
        bcs is_letter
        sec
        rts

intern_variable:
        lda NAME_KIND
        cmp #2
        bne @dynamic
        lda NAME_LEN
        cmp #1
        bne @dynamic
        ldy #0
        lda (NAMEPTR),y
        sec
        sbc #'A'
        cmp #RESIDENT_VARS
        bcs @dynamic
        clc
        adc #MAX_VARS
        tax
        lda #2
        sta VAR_TYPES,x
        rts
@dynamic:
        lda #0
        sta VAR_OFFSET
        ldx #0
@slot:
        stx SLOT
        ldx VAR_OFFSET
        lda VAR_NAMES,x
        beq @new
        cmp NAME_LEN
        bne @next
        ldx SLOT
        lda VAR_TYPES,x
        cmp NAME_KIND
        bne @next
        ldx VAR_OFFSET
        inx
        ldy #0
@match:
        lda (NAMEPTR),y
        cmp VAR_NAMES,x
        bne @next
        inx
        iny
        cpy NAME_LEN
        bne @match
        ldx SLOT
        lda ASM_EXPR
        beq @known
        lda VAR_UNDEFINED,x
        beq @known
        lda ASM_OPTIONS
        and #2
        jne undefined_label
@known:
        rts
@next:
        lda VAR_OFFSET
        clc
        adc #16
        sta VAR_OFFSET
        ldx SLOT
        inx
        cpx #MAX_VARS
        bne @slot
        jmp workspace_error
@new:
        lda ASM_EXPR
        beq @insert
        lda ASM_OPTIONS
        and #2
        jne undefined_label
@insert:
        lda NAME_LEN
        sta VAR_NAMES,x
        inx
        ldy #0
@copy:
        lda (NAMEPTR),y
        sta VAR_NAMES,x
        inx
        iny
        cpy NAME_LEN
        bne @copy
        ldx SLOT
        lda NAME_KIND
        sta VAR_TYPES,x
        lda #0
        sta VAR_LENGTHS,x
        sta VAR_EXPONENTS,x
        lda #1
        sta VAR_UNDEFINED,x
        txa
        asl a
        asl a
        tay
        lda #0
        sta VAR_NUMBERS,y
        sta VAR_NUMBERS+1,y
        sta VAR_NUMBERS+2,y
        sta VAR_NUMBERS+3,y
        rts

load_variable:
        lda VAR_TYPES,x
        cmp #1
        beq @string
        jsr zero_value
        lda ASM_EXPR
        beq @load_number
        cpx #MAX_VARS
        bcs @load_number
        lda VAR_UNDEFINED,x
        beq @load_number
        lda PC_VAR
        sta VALUE
        lda PC_VAR+1
        sta VALUE+1
        rts
@load_number:
        txa
        asl a
        asl a
        tay
        .repeat 4, byte
                lda VAR_NUMBERS+byte,y
                sta VALUE+byte
        .endrepeat
        lda VAR_TYPES,x
        bne @number_done
        lda VAR_EXPONENTS,x
        beq @number_done
        sta VALUE_EXP
        lda #REAL
        sta VT
@number_done:
        rts
@string:
        jsr string_address
        lda DEST
        sta VALUE
        lda DEST+1
        sta VALUE+1
        lda VAR_LENGTHS,x
        sta VALUE+2
        lda #0
        sta VALUE+3
        lda #1
        sta VT
        rts

store_variable:
        lda VAR_TYPES,x
        cmp #1
        beq @string
        cmp #2
        bne @dynamic_number
        txa
        pha
        jsr integer_value
        pla
        tax
        jmp @number
@dynamic_number:
        jsr numeric_only
        lda #0
        ldy VT
        cpy #REAL
        bne :+
        lda VALUE_EXP
:       sta VAR_EXPONENTS,x
@number:
        cpx #MAX_VARS
        bcs :+
        lda #0
        sta VAR_UNDEFINED,x
:       txa
        asl a
        asl a
        tay
        .repeat 4, byte
                lda VALUE+byte
                sta VAR_NUMBERS+byte,y
        .endrepeat
        rts
@string:
        lda VT
        cmp #1
        jne type_error
        lda #0
        sta VAR_UNDEFINED,x
        lda VALUE+2
        sta VAR_LENGTHS,x
        jsr string_address
        ldy #0
@copy:
        cpy VALUE+2
        beq @done
        lda (VALUE),y
        sta (DEST),y
        iny
        bne @copy
@done:
        rts

string_address:
        txa
        ror a
        ror a
        ror a
        and #$c0
        sta DEST
        txa
        lsr a
        lsr a
        clc
        adc #>STRINGS
        sta DEST+1
        rts

add_values:
        clc
        .repeat 4, byte
                lda LEFT+byte
                adc VALUE+byte
                sta VALUE+byte
        .endrepeat
        jvs overflow_error
        rts

subtract_values:
        sec
        .repeat 4, byte
                lda LEFT+byte
                sbc VALUE+byte
                sta VALUE+byte
        .endrepeat
        jvs overflow_error
        rts

negate_value:
        lda VALUE+3
        cmp #$80
        bne negate_value_unchecked
        lda VALUE
        ora VALUE+1
        ora VALUE+2
        jeq overflow_error
negate_value_unchecked:
        sec
        .repeat 4, byte
                lda #0
                sbc VALUE+byte
                sta VALUE+byte
        .endrepeat
        rts

absolute_operands:
        lda VALUE+3
        eor LEFT+3
        sta SIGN
        lda LEFT+3
        bpl :+
        sec
        .repeat 4, byte
                lda #0
                sbc LEFT+byte
                sta LEFT+byte
        .endrepeat
:       lda VALUE+3
        bpl :+
        jsr negate_value_unchecked
:       rts

multiply_values:
        jsr absolute_operands
        lda #0
        ldx #7
@clear:
        sta PRODUCT,x
        dex
        bpl @clear
        ldx #3
@clear_rem:
        sta REM32,x
        dex
        bpl @clear_rem
        lda #32
        sta ITER
@bit:
        lsr VALUE+3
        ror VALUE+2
        ror VALUE+1
        ror VALUE
        bcc @shift
        clc
        .repeat 4, byte
                lda PRODUCT+byte
                adc LEFT+byte
                sta PRODUCT+byte
        .endrepeat
        .repeat 4, byte
                lda PRODUCT_HI+byte
                adc REM32+byte
                sta PRODUCT_HI+byte
        .endrepeat
@shift:
        asl LEFT
        rol LEFT+1
        rol LEFT+2
        rol LEFT+3
        rol REM32
        rol REM32+1
        rol REM32+2
        rol REM32+3
        dec ITER
        jne @bit
        lda PRODUCT_HI
        ora PRODUCT_HI+1
        ora PRODUCT_HI+2
        ora PRODUCT_HI+3
        jne overflow_error
        ldx #3
@copy:
        lda PRODUCT,x
        sta VALUE,x
        dex
        bpl @copy
        jmp apply_sign

divide_values:
        lda VALUE
        ora VALUE+1
        ora VALUE+2
        ora VALUE+3
        jeq division_error
        lda LEFT+3
        sta MATH_INDEX
        jsr absolute_operands
        lda #0
        ldx #3
@clear:
        sta REM32,x
        sta PRODUCT,x
        dex
        bpl @clear
        lda #32
        sta ITER
@bit:
        asl LEFT
        rol LEFT+1
        rol LEFT+2
        rol LEFT+3
        rol REM32
        rol REM32+1
        rol REM32+2
        rol REM32+3
        asl PRODUCT
        rol PRODUCT+1
        rol PRODUCT+2
        rol PRODUCT+3
        ldx #3
@compare:
        lda REM32,x
        cmp VALUE,x
        bcc @next
        bne @subtract
        dex
        bpl @compare
@subtract:
        sec
        .repeat 4, byte
                lda REM32+byte
                sbc VALUE+byte
                sta REM32+byte
        .endrepeat
        inc PRODUCT
@next:
        dec ITER
        bne @bit
        lda OP
        cmp #$83
        beq @remainder
        cmp #'/'
        bne @quotient
        lda REM32
        ora REM32+1
        ora REM32+2
        ora REM32+3
        jne unsupported_error
@quotient:
        ldx #3
@copy_quotient:
        lda PRODUCT,x
        sta VALUE,x
        dex
        bpl @copy_quotient
        jmp apply_sign
@remainder:
        lda MATH_INDEX
        sta SIGN
        ldx #3
@copy_remainder:
        lda REM32,x
        sta VALUE,x
        dex
        bpl @copy_remainder
        jmp apply_sign

apply_sign:
        bit SIGN
        bmi @negative
        lda VALUE+3
        jmi overflow_error
        rts
@negative:
        lda VALUE+3
        cmp #$80
        bcc @negate
        jne overflow_error
        lda VALUE
        ora VALUE+1
        ora VALUE+2
        jne overflow_error
@negate:
        jmp negate_value_unchecked

; Decimal output consumes VALUE; powers of ten avoid sharing temporary RAM
; with callers that need to preserve their pointers across MOS output.
print_integer:
        lda VALUE+3
        bpl @nonnegative
        lda #'-'
        jsr OSWRCH
        jsr negate_value_unchecked
@nonnegative:
        lda #0
        sta NUM_SCRATCH
        ldy #0
@place:
        lda #'0'
        sta NUM_SCRATCH+1
@compare:
        lda VALUE+3
        cmp decimal_powers+3,y
        bcc @emit
        bne @subtract
        lda VALUE+2
        cmp decimal_powers+2,y
        bcc @emit
        bne @subtract
        lda VALUE+1
        cmp decimal_powers+1,y
        bcc @emit
        bne @subtract
        lda VALUE
        cmp decimal_powers,y
        bcc @emit
@subtract:
        sec
        .repeat 4, byte
                lda VALUE+byte
                sbc decimal_powers+byte,y
                sta VALUE+byte
        .endrepeat
        inc NUM_SCRATCH+1
        bne @compare
@emit:
        lda NUM_SCRATCH+1
        cmp #'0'
        bne @decimal_digit
        ldx NUM_SCRATCH
        bne @decimal_digit
        cpy #36
        bne @next
@decimal_digit:
        inc NUM_SCRATCH
        jsr OSWRCH
@next:
        iny
        iny
        iny
        iny
        cpy #40
        bne @place
        rts

decimal_powers:
        .dword 1000000000, 100000000, 10000000, 1000000, 100000
        .dword 10000, 1000, 100, 10, 1
