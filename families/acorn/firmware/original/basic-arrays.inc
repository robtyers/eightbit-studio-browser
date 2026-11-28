; The guest heap starts after the current BASIC programme. It shares normal
; Model B RAM with machine-code reservations, below the active MOS screen.

HEAP_TOP = BASIC_HEAP_TOP
HEAP_END = $1672
ARRAY_PHASE = $1676
ARRAY_FIRST = $1677
ARRAY_SECOND = $1678
ARRAY_SLOT = $1679
ARRAY_NAMES = $1700
ARRAY_TYPES = $1780
ARRAY_DIMS = $1788
ARRAY_D1 = $1790
ARRAY_D2 = $1798
ARRAY_LO = $17a0
ARRAY_HI = $17a8
BLOCK_LO = $17b0
BLOCK_HI = $17b8
BLOCK_END_LO = $17c0
BLOCK_END_HI = $17c8
ARRAY_COUNT = 8
BLOCK_COUNT = 8

.macro push_lvalue
        lda LV_ADDR
        pha
        lda LV_ADDR+1
        pha
        lda LV_KIND
        pha
        txa
        pha
.endmacro

.macro pop_lvalue
        pla
        tax
        pla
        sta LV_KIND
        pla
        sta LV_ADDR+1
        pla
        sta LV_ADDR
.endmacro

reset_heap:
        lda PROGRAM_END
        sta HEAP_TOP
        lda PROGRAM_END+1
        sta HEAP_TOP+1
        lda #BASIC_HEAP_MARKER
        sta BASIC_HEAP_ARMED
        lda #0
        ldx #BLOCK_COUNT-1
@clear:
        sta BLOCK_HI,x
        dex
        bpl @clear
        ldx #0
@names:
        sta ARRAY_NAMES,x
        inx
        bpl @names
        rts

; Checked allocation returns the start in LV_ADDR. Bounds are verified in
; full before any write, so an allocation failure leaves old values intact.
reserve_heap:
        lda VALUE+2
        ora VALUE+3
        jne workspace_error
        lda VALUE
        ora VALUE+1
        jeq range_error
        clc
        lda HEAP_TOP
        adc VALUE
        sta HEAP_END
        lda HEAP_TOP+1
        adc VALUE+1
        jcs workspace_error
        sta HEAP_END+1
        lda #$84
        jsr OSBYTE
        jcs workspace_error
        cpy HEAP_END+1
        jcc workspace_error
        bne @initialise
        cpx HEAP_END
        jcc workspace_error
@initialise:
        lda HEAP_TOP
        sta LV_ADDR
        sta SOURCE
        lda HEAP_TOP+1
        sta LV_ADDR+1
        sta SOURCE+1
        ldy #0
@zero:
        lda #0
        sta (SOURCE),y
        inc SOURCE
        bne :+
        inc SOURCE+1
:       lda SOURCE
        cmp HEAP_END
        bne @zero
        lda SOURCE+1
        cmp HEAP_END+1
        bne @zero
        lda HEAP_END
        sta HEAP_TOP
        lda HEAP_END+1
        sta HEAP_TOP+1
        rts

statement_dim:
@definition:
        jsr typed_name
        jsr peek
        cmp #'('
        bne @reserve
        jsr dimension_array
        jmp @separator
@reserve:
        jsr dimension_block
@separator:
        jsr peek
        cmp #','
        jne finish_statement
        jsr advance
        jmp @definition

dimension_block:
        lda NAME_KIND
        cmp #1
        jeq type_error
        jsr intern_variable
        txa
        pha
        jsr expression
        jsr number_only
        inc VALUE
        bne :+
        inc VALUE+1
        bne :+
        inc VALUE+2
        bne :+
        inc VALUE+3
:       ldx #0
@find:
        lda BLOCK_HI,x
        beq @found
        inx
        cpx #BLOCK_COUNT
        bcc @find
        jmp workspace_error
@found:
        txa
        pha
        jsr reserve_heap
        pla
        tax
        lda LV_ADDR
        sta BLOCK_LO,x
        lda LV_ADDR+1
        sta BLOCK_HI,x
        lda HEAP_END
        sta BLOCK_END_LO,x
        lda HEAP_END+1
        sta BLOCK_END_HI,x
        jsr zero_value
        lda LV_ADDR
        sta VALUE
        lda LV_ADDR+1
        sta VALUE+1
        pla
        tax
        jmp store_variable

dimension_array:
        jsr lookup_array
        jcs array_exists
        cpx #ARRAY_COUNT
        jcs workspace_error
        txa
        pha
        lda NAMEPTR
        pha
        lda NAMEPTR+1
        pha
        lda NAME_KIND
        pha
        lda NAME_LEN
        pha
        jsr advance
        jsr array_index
        pha
        jsr peek
        cmp #','
        bne @one
        jsr advance
        jsr array_index
        pha
        lda #2
        bne @close
@one:
        lda #0
        pha
        lda #1
@close:
        sta ARRAY_PHASE
        lda #')'
        jsr expect
        pla
        sta ARRAY_SECOND
        pla
        sta ARRAY_FIRST
        pla
        sta NAME_LEN
        pla
        sta NAME_KIND
        sta LV_KIND
        pla
        sta NAMEPTR+1
        pla
        sta NAMEPTR
        pla
        sta ARRAY_SLOT
        ; (bound 1 + 1) * (bound 2 + 1 or 1) * element size.
        jsr zero_value
        lda ARRAY_FIRST
        sta VALUE
        inc VALUE
        bne :+
        inc VALUE+1
:       jsr copy_value_left
        jsr zero_value
        lda ARRAY_SECOND
        sta VALUE
        inc VALUE
        bne :+
        inc VALUE+1
:       jsr multiply_values
        jsr array_stride
        jsr reserve_heap
        ldx ARRAY_SLOT
        lda LV_KIND
        sta ARRAY_TYPES,x
        lda ARRAY_PHASE
        sta ARRAY_DIMS,x
        lda ARRAY_FIRST
        sta ARRAY_D1,x
        lda ARRAY_SECOND
        sta ARRAY_D2,x
        lda LV_ADDR
        sta ARRAY_LO,x
        lda LV_ADDR+1
        sta ARRAY_HI,x
        txa
        asl a
        asl a
        asl a
        asl a
        tax
        lda NAME_LEN
        sta ARRAY_NAMES,x
        inx
        ldy #0
@name:
        lda (NAMEPTR),y
        sta ARRAY_NAMES,x
        inx
        iny
        cpy NAME_LEN
        bne @name
        rts

array_index:
        jsr expression
        jsr number_only
        lda VALUE+1
        ora VALUE+2
        ora VALUE+3
        jne bad_subscript
        lda VALUE
        rts

; Compare the case-sensitive spelling and suffix independently from scalars.
; Carry set for an existing exact descriptor; clear gives the first free slot.
lookup_array:
        lda #0
        sta VAR_OFFSET
        ldx #0
@slot:
        stx SLOT
        ldx VAR_OFFSET
        lda ARRAY_NAMES,x
        beq @missing
        cmp NAME_LEN
        bne @next
        ldx SLOT
        lda ARRAY_TYPES,x
        cmp NAME_KIND
        bne @next
        ldx VAR_OFFSET
        inx
        ldy #0
@characters:
        lda (NAMEPTR),y
        cmp ARRAY_NAMES,x
        bne @next
        inx
        iny
        cpy NAME_LEN
        bcc @characters
        ldx SLOT
        sec
        rts
@next:
        lda VAR_OFFSET
        clc
        adc #16
        sta VAR_OFFSET
        ldx SLOT
        inx
        cpx #ARRAY_COUNT
        bcc @slot
        clc
        rts
@missing:
        ldx SLOT
        clc
        rts

parse_lvalue:
        jsr typed_name
        jsr peek
        cmp #'('
        beq @array
        jsr intern_variable
        lda VAR_TYPES,x
        sta LV_KIND
        rts
@array:
        jsr lookup_array
        jcc unknown_array
        txa
        pha
        jsr advance
        jsr array_index
        pha
        jsr peek
        cmp #','
        bne @one
        jsr advance
        jsr array_index
        pha
        lda #2
        bne @close
@one:
        lda #0
        pha
        lda #1
@close:
        sta ARRAY_PHASE
        lda #')'
        jsr expect
        pla
        sta ARRAY_SECOND
        pla
        sta ARRAY_FIRST
        pla
        sta ARRAY_SLOT
        tax
        lda ARRAY_DIMS,x
        cmp ARRAY_PHASE
        jne bad_subscript
        lda ARRAY_D1,x
        cmp ARRAY_FIRST
        jcc bad_subscript
        lda ARRAY_D2,x
        cmp ARRAY_SECOND
        jcc bad_subscript
        lda ARRAY_TYPES,x
        sta LV_KIND
        ; Address the rightmost subscript fastest, including index zero.
        jsr zero_value
        lda ARRAY_FIRST
        sta VALUE
        jsr copy_value_left
        jsr zero_value
        ldx ARRAY_SLOT
        lda ARRAY_D2,x
        sta VALUE
        inc VALUE
        bne :+
        inc VALUE+1
:       jsr multiply_values
        clc
        lda VALUE
        adc ARRAY_SECOND
        sta VALUE
        bcc :+
        inc VALUE+1
:       jsr array_stride
        ldx ARRAY_SLOT
        clc
        lda VALUE
        adc ARRAY_LO,x
        sta LV_ADDR
        lda VALUE+1
        adc ARRAY_HI,x
        sta LV_ADDR+1
        ldx #$ff
        rts

array_stride:
        jsr copy_value_left
        jsr zero_value
        ldx LV_KIND
        lda stride,x
        sta VALUE
        jmp multiply_values
stride:
        .byte 5, MAX_STRING+1, 4

load_lvalue:
        cpx #$ff
        jne load_variable
        jsr zero_value
        lda LV_KIND
        cmp #1
        beq @string
        ldy #0
        cmp #2
        beq @integer
        lda (LV_ADDR),y
        sta VALUE_EXP
        lda #REAL
        sta VT
        iny
@integer:
        ldx #0
@number:
        lda (LV_ADDR),y
        sta VALUE,x
        iny
        inx
        cpx #4
        bcc @number
        rts
@string:
        ldy #0
        lda (LV_ADDR),y
        sta VALUE+2
        clc
        lda LV_ADDR
        adc #1
        sta VALUE
        lda LV_ADDR+1
        adc #0
        sta VALUE+1
        lda #1
        sta VT
        rts

store_lvalue:
        cpx #$ff
        jne store_variable
        lda LV_KIND
        cmp #1
        beq @string
        cmp #2
        beq @integer
        jsr numeric_only
        lda VT
        cmp #REAL
        beq :+
        jsr real_from_integer
:       ldy #0
        lda VALUE_EXP
        sta (LV_ADDR),y
        iny
        bne @number
@integer:
        jsr integer_value
        ldy #0
@number:
        ldx #0
@byte:
        lda VALUE,x
        sta (LV_ADDR),y
        iny
        inx
        cpx #4
        bcc @byte
        rts
@string:
        lda VT
        cmp #1
        jne type_error
        ldy #0
        lda VALUE+2
        sta (LV_ADDR),y
        clc
        lda LV_ADDR
        adc #1
        sta DEST
        lda LV_ADDR+1
        adc #0
        sta DEST+1
@character:
        cpy VALUE+2
        beq @done
        lda (VALUE),y
        sta (DEST),y
        iny
        bne @character
@done:
        rts

array_exists:
        lda #<array_exists_message
        ldx #>array_exists_message
        jmp fail
unknown_array:
        lda #<unknown_array_message
        ldx #>unknown_array_message
        jmp fail
bad_subscript:
        lda #<subscript_message
        ldx #>subscript_message
        jmp fail

array_exists_message: .asciiz "Array already dimensioned"
unknown_array_message: .asciiz "Array not dimensioned"
subscript_message: .asciiz "Bad subscript"
