; Independently implemented BBC BASIC II binary floating point. See Mark
; Plumbley's BASIC ROM User Guide §2.2.2 for the published packed format.
; Working mantissas use little-endian magnitude plus one guard byte. Working
; exponents are signed 16-bit biased values; the stored exponent is one byte.

RFA = $1600                  ; guard, four mantissa bytes, exponent word, sign
RFB = $1608
RF_PRODUCT = $1610
RF_TERM = $1618
RF_MULTIPLIER = $1620
RF_COUNT = $1624
RF_STICKY = $1625
RF_REMAINDER = $1627          ; 32-bit remainder plus one carry byte
RF_SCALE = $1630             ; signed base-10 scale while reading the literal
RF_DEC_FLAGS = $1632          ; bit 7=radix point, bit 6=at least one digit
RF_DEC_DIGITS = $1633
RF_DEC_EXP = $1634
RF_DEC_SIGN = $1635
RF_DEC_LOST = $1636
RF_PRINT_E = $1637
RF_PRINT_I = $1638
RF_PRINT_DIGITS = $1640
RF_PRINT_LENGTH = $164a
RF_SAVED_CURSOR = $164b

; Load VALUE into the working arithmetic accumulator. Helpers leave the
; language cursor, original scalar table and MOS parameter blocks alone.
real_unpack:
        lda #0
        sta RFA
        sta RFA+6
        sta RFA+7
        lda VT
        cmp #REAL
        beq @packed
        lda #$a0                    ; 2^32 before normalising an integer
        sta RFA+5
        lda VALUE+3
        bpl @copy
        sta RFA+7
        sec
        .repeat 4, byte
                lda #0
                sbc VALUE+byte
                sta RFA+1+byte
        .endrepeat
        jmp real_normalise
@packed:
        lda VALUE_EXP
        sta RFA+5
        beq real_work_zero
        lda VALUE+3
        sta RFA+7
        ora #$80
        sta RFA+4
        ldx #2
@copy_low:
        lda VALUE,x
        sta RFA+1,x
        dex
        bpl @copy_low
        rts
@copy:
        ldx #3
@copy_integer:
        lda VALUE,x
        sta RFA+1,x
        dex
        bpl @copy_integer
        jmp real_normalise

real_unpack_both:
        jsr real_unpack
        ldx #7
@copy:
        lda RFA,x
        sta RFB,x
        dex
        bpl @copy
        .repeat 4, byte
                lda LEFT+byte
                sta VALUE+byte
        .endrepeat
        lda LEFT_EXP
        sta VALUE_EXP
        lda LT
        sta VT
        jmp real_unpack

real_work_zero:
        lda #0
        ldx #7
@clear:
        sta RFA,x
        dex
        bpl @clear
        rts

real_normalise:
        lda RFA
        ora RFA+1
        ora RFA+2
        ora RFA+3
        ora RFA+4
        beq real_work_zero
@shift:
        lda RFA+4
        bmi @done
        asl RFA
        rol RFA+1
        rol RFA+2
        rol RFA+3
        rol RFA+4
        lda RFA+5
        bne :+
        dec RFA+6
:       dec RFA+5
        jmp @shift
@done:
        rts

real_pack:
        jsr real_normalise
        lda RFA+6
        bmi real_zero
        jne overflow_error
        lda RFA+5
        beq real_zero
        lda RFA
        bpl @store
        inc RFA+1
        bne @store
        inc RFA+2
        bne @store
        inc RFA+3
        bne @store
        inc RFA+4
        bne @store
        lda #$80
        sta RFA+4
        inc RFA+5
        jeq overflow_error
@store:
        lda RFA+5
        sta VALUE_EXP
        lda RFA+7
        and #$80
        sta VALUE+3
        lda RFA+4
        and #$7f
        ora VALUE+3
        sta VALUE+3
        .repeat 3, byte
                lda RFA+1+byte
                sta VALUE+byte
        .endrepeat
        lda #REAL
        sta VT
        rts

real_zero:
        jsr zero_value
        lda #REAL
        sta VT
        rts

real_from_integer:
        jsr real_unpack
        jmp real_pack

; Integer conversion truncates toward zero; INT additionally rounds a negative
; fractional result down. RF_STICKY records discarded bits for the latter.
real_truncate:
        jsr real_unpack
        lda #0
        sta RF_STICKY
        lda RFA+5
        beq @zero
        cmp #$81
        bcc @fraction
        cmp #$a1
        jcs overflow_error
        lda #$a0
        sec
        sbc RFA+5
        tay
        beq @store
@shift:
        lsr RFA+4
        ror RFA+3
        ror RFA+2
        ror RFA+1
        bcc :+
        inc RF_STICKY
:       dey
        bne @shift
@store:
        .repeat 4, byte
                lda RFA+1+byte
                sta VALUE+byte
        .endrepeat
        lda RFA+7
        sta SIGN
        lda #0
        sta VT
        jmp apply_sign
@fraction:
        inc RF_STICKY
@zero:
        jmp zero_value

real_floor:
        lda VT
        cmp #REAL
        bne @done
        lda VALUE+3
        pha
        jsr real_truncate
        pla
        bpl @done
        lda RF_STICKY
        beq @done
        sec
        lda VALUE
        sbc #1
        sta VALUE
        .repeat 3, byte
                lda VALUE+1+byte
                sbc #0
                sta VALUE+1+byte
        .endrepeat
        jvs overflow_error
@done:
        rts

real_negate:
        lda VALUE_EXP
        beq @done
        lda VALUE+3
        eor #$80
        sta VALUE+3
@done:
        rts

real_add:
        jsr real_unpack_both
        jmp real_add_work

real_subtract:
        jsr real_unpack_both
        lda RFB+7
        eor #$80
        sta RFB+7
        ; B has the opposite sign, with zero still represented by its exponent.
real_add_work:
        lda RFB+5
        jeq real_pack
        lda RFA+5
        jeq @take_b
        cmp RFB+5
        bcs @align
        jsr real_swap
@align:
        lda RFA+5
        sec
        sbc RFB+5
        beq @aligned
        cmp #41
        jcs real_pack
        tax
@right:
        lsr RFB+4
        ror RFB+3
        ror RFB+2
        ror RFB+1
        ror RFB
        bcc :+
        lda RFB
        ora #1
        sta RFB
:       dex
        bne @right
@aligned:
        lda RFA+5
        sta RFB+5
        lda RFA+7
        eor RFB+7
        bmi @difference
        clc
        .repeat 5, byte
                lda RFA+byte
                adc RFB+byte
                sta RFA+byte
        .endrepeat
        jcc real_pack
        ror RFA+4
        ror RFA+3
        ror RFA+2
        ror RFA+1
        ror RFA
        inc RFA+5
        bne :+
        inc RFA+6
:       jmp real_pack
@difference:
        ldx #4
@order:
        lda RFA,x
        cmp RFB,x
        bcc @swap
        bne @subtract
        dex
        bpl @order
        jmp real_zero
@swap:
        jsr real_swap
@subtract:
        sec
        .repeat 5, byte
                lda RFA+byte
                sbc RFB+byte
                sta RFA+byte
        .endrepeat
        jmp real_pack
@take_b:
        jsr real_swap
        jmp real_pack

real_swap:
        ldx #7
@byte:
        lda RFA,x
        ldy RFB,x
        sta RFB,x
        tya
        sta RFA,x
        dex
        bpl @byte
        rts

real_multiply:
        jsr real_unpack_both
        lda RFA+5
        jeq real_zero
        lda RFB+5
        jeq real_zero
        clc
        adc RFA+5
        sta RFA+5
        lda #0
        adc #0
        sta RFA+6
        sec
        lda RFA+5
        sbc #$80
        sta RFA+5
        bcs :+
        dec RFA+6
:       jsr real_product_sign
        lda #0
        ldx #7
@clear:
        sta RF_PRODUCT,x
        sta RF_TERM,x
        dex
        bpl @clear
        ldx #3
@operands:
        lda RFA+1,x
        sta RF_TERM,x
        lda RFB+1,x
        sta RF_MULTIPLIER,x
        dex
        bpl @operands
        lda #32
        sta RF_COUNT
@multiply:
        lsr RF_MULTIPLIER+3
        ror RF_MULTIPLIER+2
        ror RF_MULTIPLIER+1
        ror RF_MULTIPLIER
        bcc @term
        clc
        .repeat 8, byte
                lda RF_PRODUCT+byte
                adc RF_TERM+byte
                sta RF_PRODUCT+byte
        .endrepeat
@term:
        asl RF_TERM
        .repeat 7, byte
                rol RF_TERM+1+byte
        .endrepeat
        dec RF_COUNT
        jne @multiply
        ldx #4
@product:
        lda RF_PRODUCT+3,x
        sta RFA,x
        dex
        bpl @product
        jmp real_pack

real_product_sign:
        lda RFA+7
        eor RFB+7
        sta RFA+7
        rts

real_divide:
        jsr real_unpack_both
        lda RFB+5
        jeq division_error
        lda RFA+5
        jeq real_zero
        sec
        sbc RFB+5
        sta RFA+5
        lda #0
        sbc #0
        sta RFA+6
        clc
        lda RFA+5
        adc #$80
        sta RFA+5
        bcc :+
        inc RFA+6
:       jsr real_product_sign
        lda #0
        sta RF_REMAINDER+4
        ldx #3
@remainder:
        lda RFA+1,x
        sta RF_REMAINDER,x
        lda #0
        sta RFA+1,x
        dex
        bpl @remainder
        sta RFA
        lda #40
        sta RF_COUNT
        jsr real_remainder_order
        bcc @shift
        inc RFA+5
        bne @test
        inc RFA+6
        jmp @test
@shift:
        asl RF_REMAINDER
        .repeat 4, byte
                rol RF_REMAINDER+1+byte
        .endrepeat
        jsr real_remainder_order
@test:
        bcc @quotient
        sec
        .repeat 4, byte
                lda RF_REMAINDER+byte
                sbc RFB+1+byte
                sta RF_REMAINDER+byte
        .endrepeat
        lda RF_REMAINDER+4
        sbc #0
        sta RF_REMAINDER+4
        sec
@quotient:
        rol RFA
        rol RFA+1
        rol RFA+2
        rol RFA+3
        rol RFA+4
        dec RF_COUNT
        bne @shift
        jmp real_pack

real_remainder_order:
        lda RF_REMAINDER+4
        bne @greater
        ldx #3
@check:
        lda RF_REMAINDER,x
        cmp RFB+1,x
        bne @done
        dex
        bpl @check
@greater:
        sec
@done:
        rts

real_compare:
        jsr real_unpack_both
        lda RFA+7
        eor RFB+7
        bmi @different_signs
        lda RFA+5
        cmp RFB+5
        bne @magnitude
        ldx #4
@compare:
        lda RFA,x
        cmp RFB,x
        bne @magnitude
        dex
        bpl @compare
        lda #0
        rts
@magnitude:
        lda #$ff
        bcc @sense
        lda #1
@sense:
        bit RFA+7
        bpl @done
        eor #$fe
@done:
        rts
@different_signs:
        lda #$ff
        bit RFA+7
        bmi @done
        lda #1
        rts

; A numeric spelling retains the exact signed integer fast path until it
; explicitly uses a decimal point or scientific exponent.
numeric_literal:
        lda P
        sta RF_SAVED_CURSOR
        lda P+1
        sta RF_SAVED_CURSOR+1
@probe:
        jsr raw_peek
        cmp #'.'
        beq @real
        and #$df
        cmp #'E'
        beq @real
        jsr raw_decimal_digit
        bcs @integer
        jsr advance
        jmp @probe
@real:
        jsr restore_numeric_cursor
        jmp decimal_literal
@integer:
        jsr restore_numeric_cursor
        jmp integer_literal

restore_numeric_cursor:
        lda RF_SAVED_CURSOR
        sta P
        lda RF_SAVED_CURSOR+1
        sta P+1
        rts

raw_decimal_digit:
        jsr raw_peek
        sec
        sbc #'0'
        cmp #10
        rts

decimal_literal:
        jsr zero_value
        sta RF_SCALE
        sta RF_SCALE+1
        sta RF_DEC_FLAGS
        sta RF_DEC_DIGITS
        sta RF_DEC_LOST
@body:
        jsr raw_decimal_digit
        bcs @separator
        sta DIGIT
        lda RF_DEC_FLAGS
        ora #$40
        sta RF_DEC_FLAGS
        lda RF_DEC_DIGITS
        bne @check_precision
        lda DIGIT
        beq @fractional
@check_precision:
        lda RF_DEC_DIGITS
        cmp #9
        bcc @accumulate
        bne @discarded
        inc RF_DEC_DIGITS
        lda DIGIT
        cmp #5
        bcc @discarded
        inc RF_DEC_LOST
@discarded:
        bit RF_DEC_FLAGS
        bmi @consume
        inc RF_SCALE
        bne @consume
        inc RF_SCALE+1
        jmp @consume
@accumulate:
        inc RF_DEC_DIGITS
        jsr decimal_accumulate
@fractional:
        bit RF_DEC_FLAGS
        bpl @consume
        lda RF_SCALE
        bne :+
        dec RF_SCALE+1
:       dec RF_SCALE
@consume:
        jsr advance
        jmp @body
@separator:
        jsr raw_peek
        cmp #'.'
        bne @check_exp
        bit RF_DEC_FLAGS
        jmi syntax_error
        lda RF_DEC_FLAGS
        ora #$80
        sta RF_DEC_FLAGS
        jsr advance
        jmp @body
@check_exp:
        bit RF_DEC_FLAGS
        bvs :+
        jmp syntax_error
:
        and #$df
        cmp #'E'
        bne @convert
        jsr advance
        lda #0
        sta RF_DEC_EXP
        sta RF_DEC_SIGN
        jsr raw_peek
        cmp #'-'
        bne :+
        inc RF_DEC_SIGN
:       cmp #'-'
        beq @sign
        cmp #'+'
        bne @first
@sign:
        jsr advance
@first:
        jsr raw_decimal_digit
        jcs syntax_error
@exp_digit:
        sta DIGIT
        lda RF_DEC_EXP
        cmp #10
        jcs overflow_error
        asl a
        sta RF_DEC_EXP
        asl a
        asl a
        clc
        adc RF_DEC_EXP
        adc DIGIT
        sta RF_DEC_EXP
        jsr advance
        jsr raw_decimal_digit
        bcc @exp_digit
        ldx RF_DEC_SIGN
        bne @negative_scale
        clc
        lda RF_SCALE
        adc RF_DEC_EXP
        sta RF_SCALE
        bcc @convert
        inc RF_SCALE+1
        bcs @convert
@negative_scale:
        sec
        lda RF_SCALE
        sbc RF_DEC_EXP
        sta RF_SCALE
        bcs @convert
        dec RF_SCALE+1
@convert:
        clc
        lda RF_DEC_LOST
        adc VALUE
        sta VALUE
        .repeat 3, byte
                lda VALUE+1+byte
                adc #0
                sta VALUE+1+byte
        .endrepeat
        jsr real_from_integer
        lda VALUE_EXP
        jeq real_zero
        lda RF_SCALE+1
        bmi @scale_down
        jne overflow_error
        lda RF_SCALE
        cmp #49
        jcs overflow_error
@scale_up:
        lda RF_SCALE
        beq @done
        jsr real_times_ten
        dec RF_SCALE
        jmp @scale_up
@scale_down:
        cmp #$ff
        jne real_zero
        lda RF_SCALE
        cmp #208
        jcc real_zero
@fraction:
        jsr real_over_ten
        inc RF_SCALE
        bne @fraction
@done:
        rts

decimal_accumulate:
        .repeat 4, byte
                lda VALUE+byte
                sta LEFT+byte
        .endrepeat
        .repeat 3
                asl VALUE
                rol VALUE+1
                rol VALUE+2
                rol VALUE+3
        .endrepeat
        asl LEFT
        rol LEFT+1
        rol LEFT+2
        rol LEFT+3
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
        rts

copy_value_left:
        .repeat 4, byte
                lda VALUE+byte
                sta LEFT+byte
        .endrepeat
        lda VALUE_EXP
        sta LEFT_EXP
        lda VT
        sta LT
        rts

real_ten_right:
        jsr copy_value_left
        jsr zero_value
        lda #REAL
        sta VT
        lda #$84
        sta VALUE_EXP
        lda #$20
        sta VALUE+3
        rts

real_times_ten:
        jsr real_ten_right
        jmp real_multiply

real_over_ten:
        jsr real_ten_right
        jmp real_divide

RF_PRINT_VALUE = $164d
RF_PRINT_WHOLE = $1652
VAR_EXPONENTS = $1660

print_real:
        lda VALUE_EXP
        bne @nonzero
        lda #'0'
        jmp OSWRCH
@nonzero:
        lda VALUE+3
        bpl @normal
        and #$7f
        sta VALUE+3
        lda #'-'
        jsr OSWRCH
@normal:
        lda #0
        sta RF_PRINT_E
@normalise:
        lda VALUE_EXP
        cmp #$81
        bcc @scale_up
        cmp #$84
        bcc @digit_setup
        bne @scale_down
        lda VALUE+3
        cmp #$20
        bcc @digit_setup
@scale_down:
        jsr real_over_ten
        inc RF_PRINT_E
        jmp @normalise
@scale_up:
        jsr real_times_ten
        dec RF_PRINT_E
        jmp @normalise
@digit_setup:
        lda #0
        sta RF_PRINT_I
@digit:
        .repeat 4, byte
                lda VALUE+byte
                sta RF_PRINT_VALUE+byte
        .endrepeat
        lda VALUE_EXP
        sta RF_PRINT_VALUE+4
        jsr real_truncate
        ldx RF_PRINT_I
        lda VALUE
        sta RF_PRINT_DIGITS,x
        cpx #9
        beq @round
        .repeat 4, byte
                lda RF_PRINT_VALUE+byte
                sta LEFT+byte
        .endrepeat
        lda RF_PRINT_VALUE+4
        sta LEFT_EXP
        lda #REAL
        sta LT
        jsr real_subtract
        jsr real_times_ten
        inc RF_PRINT_I
        jmp @digit
@round:
        cmp #5
        bcc @trim
        ldx #8
@carry:
        inc RF_PRINT_DIGITS,x
        lda RF_PRINT_DIGITS,x
        cmp #10
        bcc @trim
        lda #0
        sta RF_PRINT_DIGITS,x
        dex
        bpl @carry
        inc RF_PRINT_E
        inc RF_PRINT_DIGITS
@trim:
        ldx #9
@digit_length:
        dex
        beq @save_length
        lda RF_PRINT_DIGITS,x
        beq @digit_length
@save_length:
        inx
        stx RF_PRINT_LENGTH
        ldx #0
        lda RF_PRINT_E
        bmi @negative_exp
        cmp #9
        bcs @scientific
        clc
        adc #1
        sta RF_PRINT_WHOLE
@fixed:
        cpx RF_PRINT_WHOLE
        bne @fixed_digit
        cpx RF_PRINT_LENGTH
        bcs @done
        lda #'.'
        jsr OSWRCH
@fixed_digit:
        cpx RF_PRINT_LENGTH
        bcc @emit
        cpx RF_PRINT_WHOLE
        bcs @done
        lda #'0'
        bne @emit_fixed
@emit:
        lda RF_PRINT_DIGITS,x
        ora #'0'
@emit_fixed:
        jsr OSWRCH
        inx
        bne @fixed
@negative_exp:
        cmp #$fc
        bcc @scientific
        lda #'0'
        jsr OSWRCH
        lda #'.'
        jsr OSWRCH
        ldy RF_PRINT_E
        iny
@leading_zero:
        beq @fraction
        lda #'0'
        jsr OSWRCH
        iny
        bne @leading_zero
@fraction:
        jsr emit_real_digits
@done:
        rts
@scientific:
        lda RF_PRINT_DIGITS
        ora #'0'
        jsr OSWRCH
        ldx #1
        cpx RF_PRINT_LENGTH
        beq @exponent
        lda #'.'
        jsr OSWRCH
        jsr emit_real_digits
@exponent:
        lda #'E'
        jsr OSWRCH
        jsr zero_value
        lda RF_PRINT_E
        sta VALUE
        bpl :+
        lda #$ff
        sta VALUE+1
        sta VALUE+2
        sta VALUE+3
:       jmp print_integer

emit_real_digits:
        cpx RF_PRINT_LENGTH
        beq @done
        lda RF_PRINT_DIGITS,x
        ora #'0'
        jsr OSWRCH
        inx
        bne emit_real_digits
@done:
        rts
