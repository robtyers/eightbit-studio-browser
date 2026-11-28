; BASIC-level syntax for the public MOS filing, display and sound calls.
; Parsing completes before the operation starts. Media stays in guest DFS.

OSFILE = $ffdd
FILE_BLOCK = $1050
PLOT_BLOCK = $1064
SOUND_BLOCK = $1070
VDU_BUFFER = $1080
VDU_LENGTH = $16a0
SOUND_COUNT = $16a1

statement_load:
        jsr file_arguments
        lda #$ff
        jsr basic_osfile
        jcs disc_error
        cmp #1
        jne disc_error
        lda FILE_BLOCK+12
        ora FILE_BLOCK+13
        jne corrupt_error
        clc
        lda FILE_BLOCK+10
        adc #<PAGE_ADDR
        sta PROGRAM_END
        lda FILE_BLOCK+11
        adc #>PAGE_ADDR
        sta PROGRAM_END+1
        jcs corrupt_error
        jsr validate_program
        jsr clear_values
        jsr reset_data_cursor
        jmp prompt

statement_save:
        jsr validate_program
        jsr file_arguments
        lda #<PAGE_ADDR
        sta FILE_BLOCK+6
        sta FILE_BLOCK+10
        lda #>PAGE_ADDR
        sta FILE_BLOCK+7
        sta FILE_BLOCK+11
        lda PROGRAM_END
        sta FILE_BLOCK+14
        lda PROGRAM_END+1
        sta FILE_BLOCK+15
        lda #0
        jsr basic_osfile
        jcs disc_error
        jmp finish_statement

file_arguments:
        jsr expression
        lda VT
        cmp #1
        jne type_error
        jsr filename_from_value
        jsr require_statement_end
        ldx #17
        lda #0
@clear:
        sta FILE_BLOCK,x
        dex
        bpl @clear
        lda #<FILENAME
        sta FILE_BLOCK
        lda #>FILENAME
        sta FILE_BLOCK+1
        lda #<PAGE_ADDR
        sta FILE_BLOCK+2
        lda #>PAGE_ADDR
        sta FILE_BLOCK+3
        rts

basic_osfile:
        ldx #<FILE_BLOCK
        ldy #>FILE_BLOCK
        jmp OSFILE

statement_mode:
        jsr expression
        jsr integer_value
        jsr unsigned_byte
        jsr require_statement_end
        lda VALUE
        jsr mode_number
        jmp finish_statement

mode_number:
        cmp #7
        beq @select
        cmp #4
        jne unsupported_error
@select:
        pha
        lda #0
        sta MOS_MODE_DENIED
        lda #22
        jsr OSWRCH
        pla
        jsr OSWRCH
        jmp check_mode_denial

check_mode_denial:
        lda MOS_MODE_DENIED
        jne workspace_error
        rts

statement_cls:
        lda #12
        bne single_vdu
statement_clg:
        lda #16
single_vdu:
        pha
        jsr require_statement_end
        pla
        jsr OSWRCH
        jmp finish_statement

statement_move:
        lda #4
        bne plot_coordinates
statement_draw:
        lda #5
        bne plot_coordinates
statement_plot:
        jsr expression
        jsr integer_value
        jsr unsigned_byte
        cmp #4
        beq @code
        cmp #5
        beq @code
        cmp #69
        jne unsupported_error
@code:
        pha
        lda #','
        jsr expect
        pla
plot_coordinates:
        sta PLOT_BLOCK
        jsr signed_word_expression
        lda VALUE
        sta PLOT_BLOCK+1
        lda VALUE+1
        sta PLOT_BLOCK+2
        lda #','
        jsr expect
        jsr signed_word_expression
        lda VALUE
        sta PLOT_BLOCK+3
        lda VALUE+1
        sta PLOT_BLOCK+4
        jsr require_statement_end
        lda #25
        jsr OSWRCH
        ldx #0
@packet:
        lda PLOT_BLOCK,x
        jsr OSWRCH
        inx
        cpx #5
        bcc @packet
        jmp finish_statement

statement_sound:
        lda #0
        sta SOUND_COUNT
@word:
        jsr signed_word_expression
        ldx SOUND_COUNT
        lda VALUE
        sta SOUND_BLOCK,x
        inx
        lda VALUE+1
        sta SOUND_BLOCK,x
        inx
        stx SOUND_COUNT
        cpx #8
        bcs @send
        lda #','
        jsr expect
        jmp @word
@send:
        jsr require_statement_end
        lda #7
        ldx #<SOUND_BLOCK
        ldy #>SOUND_BLOCK
        jsr OSWORD
        jcs range_error
        jmp finish_statement

; A VDU list uses comma-separated bytes and semicolon-terminated words.
; MOS owns the display packet parser and protects the heap at mode change.
statement_vdu:
        lda #0
        sta VDU_LENGTH
@element:
        jsr expression
        jsr integer_value
        jsr peek
        cmp #';'
        beq @word
        jsr unsigned_byte
        jsr vdu_append
        jmp @separator
@word:
        jsr check_signed_word
        lda VALUE
        jsr vdu_append
        lda VALUE+1
        jsr vdu_append
        jsr advance
@separator:
        jsr peek
        cmp #','
        bne @tail
        jsr advance
        jmp @element
@tail:
        cmp #13
        beq @send
        cmp #':'
        beq @send
        cmp #$8b
        jne @element
@send:
        lda #0
        sta MOS_MODE_DENIED
        tax
@next:
        lda VDU_BUFFER,x
        jsr OSWRCH
        inx
        cpx VDU_LENGTH
        bcc @next
        jsr check_mode_denial
        jmp finish_statement

vdu_append:
        ldx VDU_LENGTH
        cpx #128
        jcs range_error
        sta VDU_BUFFER,x
        inc VDU_LENGTH
        rts

unsigned_byte:
        lda VALUE+1
        ora VALUE+2
        ora VALUE+3
        jne range_error
        lda VALUE
        rts

signed_word_expression:
        jsr expression
        jsr integer_value
check_signed_word:
        lda VALUE+1
        bmi @negative
        lda VALUE+2
        ora VALUE+3
        jne range_error
        rts
@negative:
        lda VALUE+2
        and VALUE+3
        cmp #$ff
        jne range_error
        rts
