; Programme text consists of published CR/high/low/length records and the
; CR/FF sentinel. Record movement is in-place and preserves unrelated RAM.

check_line_number:
        lda VALUE+2
        ora VALUE+3
        jne range_error
        lda VALUE+1
        jmi range_error
        rts

read_line_number:
        jsr peek
        cmp #$8d
        beq @encoded
        cmp #'0'
        jcc syntax_error
        cmp #'9'+1
        jcs syntax_error
        jsr integer_literal
        jsr check_line_number
        jmp @save_target
@encoded:
        jsr advance
        jsr zero_value
        jsr reference_byte
        eor #$54
        sta DIGIT
        jsr reference_byte
        and #$3f
        sta VALUE
        lda DIGIT
        asl a
        asl a
        and #$c0
        ora VALUE
        sta VALUE
        jsr reference_byte
        and #$3f
        sta VALUE+1
        lda DIGIT
        asl a
        asl a
        asl a
        asl a
        and #$c0
        ora VALUE+1
        sta VALUE+1
        jmi range_error
@save_target:
        lda VALUE
        sta TARGET
        lda VALUE+1
        sta TARGET+1
        rts

reference_byte:
        jsr raw_peek
        cmp #$40
        jcc syntax_error
        cmp #$80
        jcs syntax_error
        pha
        jsr advance
        pla
        rts

initial_scan:
        lda #<PAGE_ADDR
        sta SCAN
        lda #>PAGE_ADDR
        sta SCAN+1
        rts

next_scan:
        ; A MOS command or guest assembly can write to PAGE. A damaged
        ; record must never hold this scanner on the same address.
        lda #4
        jsr scan_bytes_available
        ldy #0
        lda (SCAN),y
        cmp #13
        jne corrupt_error
        ldy #3
        lda (SCAN),y
        cmp #5
        jcc corrupt_error
        jsr scan_bytes_available
        lda TEMP
        sta SCAN
        lda TEMP+1
        sta SCAN+1
        rts

; SCAN is the first record >= TARGET, or the sentinel. Carry means exact match.
seek_line:
        jsr validate_program
        jsr initial_scan
@record:
        ldy #1
        lda (SCAN),y
        cmp #$ff
        beq @missing
        cmp TARGET+1
        bcc @next
        bne @missing
        iny
        lda (SCAN),y
        cmp TARGET
        bcc @next
        bne @missing
        sec
        rts
@next:
        jsr next_scan
        jmp @record
@missing:
        clc
        rts

validate_program:
        lda PROGRAM_END+1
        cmp #>PAGE_ADDR
        jcc corrupt_error
        cmp #>HIMEM_ADDR
        bcc @bounds_ok
        jne corrupt_error
        lda PROGRAM_END
        jne corrupt_error
@bounds_ok:
        jsr initial_scan
        lda #$ff
        sta NUMBER+1
@record:
        lda #2
        jsr scan_bytes_available
        ldy #0
        lda (SCAN),y
        cmp #13
        jne corrupt_error
        iny
        lda (SCAN),y
        cmp #$ff
        beq @sentinel
        jmi corrupt_error
        lda #4
        jsr scan_bytes_available
        ldy #1
        lda NUMBER+1
        bmi @store_number
        cmp (SCAN),y
        jcc @store_number
        jne corrupt_error
        iny
        lda NUMBER
        cmp (SCAN),y
        jcs corrupt_error
        dey
@store_number:
        lda (SCAN),y
        sta NUMBER+1
        iny
        lda (SCAN),y
        sta NUMBER
        iny
        lda (SCAN),y
        cmp #5
        jcc corrupt_error
        jsr scan_bytes_available
        lda TEMP
        sta SCAN
        lda TEMP+1
        sta SCAN+1
        jmp @record
@sentinel:
        lda TEMP
        cmp PROGRAM_END
        jne corrupt_error
        lda TEMP+1
        cmp PROGRAM_END+1
        jne corrupt_error
        rts

scan_bytes_available:
        clc
        adc SCAN
        sta TEMP
        lda SCAN+1
        adc #0
        sta TEMP+1
        cmp PROGRAM_END+1
        bcc @done
        jne corrupt_error
        lda PROGRAM_END
        cmp TEMP
        jcc corrupt_error
@done:
        rts

edit_line:
        jsr seek_line
        lda #0
        ldy #3
        bcc :+
        lda (SCAN),y
:       sta RECORD_LEN
        lda T_OUT_LEN
        beq :+
        clc
        adc #4
:       sta LINE_SIZE
        clc
        adc SCAN
        sta EDIT_TO
        lda SCAN+1
        adc #0
        sta EDIT_TO+1
        clc
        lda RECORD_LEN
        adc SCAN
        sta EDIT_FROM
        lda SCAN+1
        adc #0
        sta EDIT_FROM+1
        sec
        lda PROGRAM_END
        sbc RECORD_LEN
        sta EDIT_END
        lda PROGRAM_END+1
        sbc #0
        sta EDIT_END+1
        clc
        lda EDIT_END
        adc LINE_SIZE
        sta EDIT_END
        lda EDIT_END+1
        adc #0
        sta EDIT_END+1
        cmp #>HIMEM_ADDR
        bcc @size_fits
        jne workspace_error
        lda EDIT_END
        jne workspace_error
@size_fits:
        lda LINE_SIZE
        cmp RECORD_LEN
        jeq @write
        bcc @lower
        lda PROGRAM_END
        sta SOURCE
        lda PROGRAM_END+1
        sta SOURCE+1
        lda EDIT_END
        sta DEST
        lda EDIT_END+1
        sta DEST+1
        ldy #0
@copy_back:
        lda SOURCE
        cmp EDIT_FROM
        bne @move_back
        lda SOURCE+1
        cmp EDIT_FROM+1
        beq @write
@move_back:
        lda SOURCE
        bne :+
        dec SOURCE+1
:       dec SOURCE
        lda DEST
        bne :+
        dec DEST+1
:       dec DEST
        lda (SOURCE),y
        sta (DEST),y
        jmp @copy_back
@lower:
        lda EDIT_FROM
        sta SOURCE
        lda EDIT_FROM+1
        sta SOURCE+1
        lda EDIT_TO
        sta DEST
        lda EDIT_TO+1
        sta DEST+1
        ldy #0
@copy_forward:
        lda SOURCE
        cmp PROGRAM_END
        bne @move_forward
        lda SOURCE+1
        cmp PROGRAM_END+1
        beq @write
@move_forward:
        lda (SOURCE),y
        sta (DEST),y
        inc SOURCE
        bne :+
        inc SOURCE+1
:       inc DEST
        bne @copy_forward
        inc DEST+1
        jmp @copy_forward
@write:
        lda EDIT_END
        sta PROGRAM_END
        lda EDIT_END+1
        sta PROGRAM_END+1
        lda LINE_SIZE
        beq @done
        ldy #0
        lda #13
        sta (SCAN),y
        iny
        lda TARGET+1
        sta (SCAN),y
        iny
        lda TARGET
        sta (SCAN),y
        iny
        lda LINE_SIZE
        sta (SCAN),y
        ldx #0
@text:
        iny
        lda TOKENS,x
        sta (SCAN),y
        inx
        cpx T_OUT_LEN
        bne @text
@done:
        rts

statement_list:
        ; LIST on the prompt is the initial listing contract.
        lda RUNNING
        jne unsupported_error
        jsr require_statement_end
        jsr validate_program
        jsr initial_scan
@record:
        ldy #1
        lda (SCAN),y
        cmp #$ff
        jeq prompt
        sta VALUE+1
        iny
        lda (SCAN),y
        sta VALUE
        lda #0
        sta VALUE+2
        sta VALUE+3
        sta LITERAL
        jsr print_integer
        lda #' '
        jsr OSWRCH
        ldy #3
        lda (SCAN),y
        sta RECORD_LEN
        clc
        adc SCAN
        sta LIMIT
        lda SCAN+1
        adc #0
        sta LIMIT+1
        clc
        lda SCAN
        adc #4
        sta P
        lda SCAN+1
        adc #0
        sta P+1
@text:
        bit $ff
        jmi escape_error
        jsr raw_peek
        cmp #13
        beq @newline
        ldx LITERAL
        bne @ascii
        cmp #$8d
        beq @reference
        cmp #$dc
        beq @literal
        cmp #$f4
        bne @check_token
@literal:
        inc LITERAL
@check_token:
        bmi @keyword
@ascii:
        jsr OSWRCH
        jsr advance
        jmp @text
@keyword:
        cmp #$cf
        bcc @table
        cmp #$d4
        bcs @table
        sec
        sbc #$40
@table:
        and #$7f
        tax
        lda keyword_lo,x
        sta TEMP
        lda keyword_hi,x
        sta TEMP+1
        ldy #0
@letters:
        lda (TEMP),y
        beq @word_done
        jsr OSWRCH
        iny
        bne @letters
@word_done:
        jsr advance
        jmp @text
@reference:
        jsr read_line_number
        jsr print_integer
        jmp @text
@newline:
        jsr OSNEWL
        jsr next_scan
        jmp @record

; Match the longest known keyword, respecting identifier boundaries. Literal
; quoted text, REM, DATA and statement-leading star commands stay untouched.
tokenise_input:
        lda SOURCE
        sta TPOS
        lda #0
        sta T_OUT_LEN
        sta T_REFS
        lda #1
        sta T_INIT
@item:
        bit $ff
        jmi escape_error
        ldx TPOS
        cpx T_IN_LEN
        jeq @done
        lda RAW,x
        cmp #' '
        jeq @single
        cmp #'"'
        jeq @quoted
        cmp #'*'
        bne @try_reference
        lda T_INIT
        jne @literal
@try_reference:
        lda T_REFS
        beq @search
        lda RAW,x
        cmp #'0'
        bcc @search
        cmp #'9'+1
        jcc @reference
@search:
        lda #0
        sta TLEN
        ldx #0
@token:
        stx TINDEX
        lda keyword_lo,x
        sta CANDIDATE
        lda keyword_hi,x
        sta CANDIDATE+1
        ldy #0
        ldx TPOS
@letters:
        lda (CANDIDATE),y
        beq @candidate_end
        cpx T_IN_LEN
        bcs @continue
        cmp RAW,x
        bne @continue
        iny
        inx
        bne @letters
@candidate_end:
        tya
        cmp TLEN
        bcc @continue
        beq @continue
        ldx TINDEX
        lda keyword_flags,x
        and #1
        beq @selected
        tya
        clc
        adc TPOS
        tax
        cpx T_IN_LEN
        beq @selected
        lda RAW,x
        jsr is_identifier
        bcs @continue
@selected:
        sty TLEN
        lda TINDEX
        sta T_BEST
@continue:
        ldx TINDEX
        inx
        bpl @token
        lda TLEN
        beq @no_token
        lda TPOS
        clc
        adc TLEN
        sta TPOS
        ldx T_BEST
        lda keyword_flags,x
        sta T_KIND
        txa
        ora #$80
        ldx T_INIT
        beq @emit_token
        cmp #$8f
        bcc @emit_token
        cmp #$94
        bcs @emit_token
        clc
        adc #$40
@emit_token:
        jsr emit_byte
        lda T_KIND
        and #2
        sta T_REFS
        lda T_KIND
        and #4
        sta T_INIT
        lda T_KIND
        and #8
        jne @literal
        lda T_KIND
        and #16
        jne @name
        jmp @item
@no_token:
        ldx TPOS
        lda RAW,x
        jsr is_letter
        bcs @name
        lda RAW,x
        cmp #':'
        bne @punctuation
        lda #1
        sta T_INIT
        lda #0
        sta T_REFS
        jmp @single
@punctuation:
        cmp #','
        beq @single
        cmp #'&'
        beq @hex_literal
        lda #0
        sta T_REFS
        sta T_INIT
@single:
        jsr copy_byte
        jmp @item
@quoted:
        jsr copy_byte
@quote_character:
        ldx TPOS
        cpx T_IN_LEN
        jcs syntax_error
        lda RAW,x
        cmp #'"'
        beq @single
        jsr copy_byte
        jmp @quote_character
@literal:
        ldx TPOS
        cpx T_IN_LEN
        jeq @done
        jsr copy_byte
        jmp @literal
@name:
        lda #0
        sta T_REFS
        sta T_INIT
@name_character:
        ldx TPOS
        cpx T_IN_LEN
        jeq @done
        lda RAW,x
        jsr is_identifier
        jcc @item
        jsr copy_byte
        jmp @name_character
@hex_literal:
        lda #0
        sta T_INIT
        sta T_REFS
        jsr copy_byte
@hex_character:
        ldx TPOS
        cpx T_IN_LEN
        jeq @done
        lda RAW,x
        sec
        sbc #'0'
        cmp #10
        bcc @copy_hex
        lda RAW,x
        and #$df
        sec
        sbc #'A'
        cmp #6
        jcs @item
@copy_hex:
        jsr copy_byte
        jmp @hex_character
@reference:
        lda TPOS
        sta P
        lda #>RAW
        sta P+1
        jsr integer_literal
        jsr check_line_number
        lda P
        sta TPOS
        lda #$8d
        jsr emit_byte
        lda VALUE+1
        and #$c0
        lsr a
        lsr a
        lsr a
        lsr a
        eor #$54
        sta DIGIT
        lda VALUE
        and #$c0
        lsr a
        lsr a
        eor DIGIT
        jsr emit_byte
        lda VALUE
        and #$3f
        ora #$40
        jsr emit_byte
        lda VALUE+1
        and #$3f
        ora #$40
        jsr emit_byte
        jmp @item
@done:
        rts

copy_byte:
        ldx TPOS
        lda RAW,x
        inc TPOS
emit_byte:
        ldx T_OUT_LEN
        cpx #251
        jcs range_error
        sta TOKENS,x
        inc T_OUT_LEN
        rts

.include "basic-keywords.inc"
