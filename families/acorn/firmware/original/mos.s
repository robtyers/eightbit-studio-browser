; SPDX-License-Identifier: Apache-2.0
; Original BBC Model B MOS for the Eightbit Studio development profile.
; Hardware and public ABI from the BBC User Guide ch. 43–45, Advanced User Guide
; ch. 18–19, 22–23 and the Acorn Model A/B service manual, keyboard diagram 9.6.

.setcpu "6502"
.include "basic-mos-contract.inc"

.import dfs_boot, dfs_reset, dfs_cancel, dfs_input, dfs_nmi
.import dfs_oscli, dfs_osfind, dfs_osbget, dfs_osfile
.export mos_reset, mos_irq, mos_oswrch, mos_osrdch, mos_osword, mos_osbyte, mos_osnewl

CRTC_ADDR   = $fe00
CRTC_DATA   = $fe01
VIDEO_ULA   = $fe20
ROMSEL      = $fe30
SYS_PB      = $fe40
SYS_DDRB    = $fe42
SYS_DDRA    = $fe43
SYS_T1CL    = $fe44
SYS_T1CH    = $fe45
SYS_ACR     = $fe4b
SYS_IFR     = $fe4d
SYS_IER     = $fe4e
SYS_PA      = $fe4f
USER_IFR    = $fe6d
USER_IER    = $fe6e

USERV       = $0200
BRKV        = $0202
IRQ1V       = $0204
IRQ2V       = $0206
CLIV        = $0208
BYTEV       = $020a
WORDV       = $020c
WRCHV       = $020e
RDCHV       = $0210
FILEV       = $0212
ARGSV       = $0214
BGETV       = $0216
BPUTV       = $0218
GBPBV       = $021a
FINDV       = $021c
ERROR       = $fd
ESCAPE      = $ff

SCREEN      = $7c00
BITMAP      = $5800
PARAM_START = $0800
BLOCK_SIZE  = 5
SOUND_BLOCK = 8
COLUMNS     = 40
ROWS        = 25
BITMAP_ROWS = 32
CENTISECOND = 9998 ; Free-running T1 reloads in latch + 2 clocks at 1 MHz.
KEY_DELAY   = 50
KEY_REPEAT  = 8

screen_addr  = $00 ; 2 bytes
vdu_target   = $02 ; 2 bytes
vdu_char     = $04
cursor_x     = $05
cursor_y     = $06
vdu_command  = $07
vdu_args     = $08
key_caps     = $0a
key_lock     = $0b
key_previous = $0c
key_tick     = $0d
key_delay    = $0e
key_shift    = $0f
key_value    = $10
escape_down  = $11
read_value   = $12
word_block   = $13 ; 2 bytes
line_buffer  = $15 ; 2 bytes
line_length  = $17
line_limit   = $18
line_minimum = $19
line_maximum = $1a
boot_shift   = $1b
screen_mode  = $1c
last_page    = $1d
text_rows    = $1e
bitmap_src   = $1f ; 2 bytes

vdu_params   = $0224 ; up to nine VDU arguments

boot_magic   = $02f0 ; 2 bytes
elapsed      = $02f2 ; 5 little-endian centiseconds

.segment "MOS"

mos_reset:
    sei
    cld
    ldx #$ff
    txs

    lda #0
    ldx #boot_shift
@clear_workspace:
    sta $00,x
    dex
    bpl @clear_workspace
    sta ESCAPE
    sta BASIC_HEAP_ARMED
    sta MOS_MODE_DENIED

    ldx #mos_vector_defaults_end - mos_vector_defaults - 1
@init_vectors:
    lda mos_vector_defaults,x
    sta USERV,x
    dex
    bpl @init_vectors

    lda #$7f
    sta SYS_IER
    sta USER_IER
    sta SYS_IFR
    sta USER_IFR
    lda #$0f
    sta SYS_DDRB
    lda #$7f
    sta SYS_DDRA
    lda #$03
    sta SYS_PB ; Clear IC32 latch output 3 to select the addressed key.

    lda #1
    sta key_caps
    jsr mos_key_state ; CTRL+Break resets the elapsed clock.
    bcs @cold_clock
    lda boot_magic
    cmp #$37
    bne @cold_clock
    lda boot_magic+1
    cmp #$76
    beq @init_clock
@cold_clock:
    lda #0
    ldx #4
@clear_elapsed:
    sta elapsed,x
    dex
    bpl @clear_elapsed
    lda #$37
    sta boot_magic
    lda #$76
    sta boot_magic+1
@init_clock:
    lda #0
    jsr mos_key_state
    rol boot_shift ; Save the physical Shift level before clearing the screen.
    lda #$40
    sta SYS_ACR
    lda #<CENTISECOND
    sta SYS_T1CL
    lda #>CENTISECOND
    sta SYS_T1CH
    lda #$c0
    sta SYS_IER

    lda #3
    sta ROMSEL
    jsr mos_silence
    cli
    jsr mos_mode7
    jsr dfs_reset
    ldy #0
@banner:
    lda mos_banner,y
    beq @boot
    jsr $ffee
    iny
    bne @banner
@boot:
    lda boot_shift
    beq @language
    jsr dfs_boot
@language:
    jmp $8000

mos_vector_defaults:
    .word mos_unavailable, mos_reset, mos_clock_irq, mos_unclaimed_irq
    .word mos_cli, mos_osbyte, mos_osword, mos_oswrch, mos_osrdch
    .word mos_file, mos_unavailable, mos_bget, mos_unavailable, mos_unavailable
    .word mos_find, mos_unavailable, mos_unavailable, mos_unavailable
mos_vector_defaults_end:
.assert mos_vector_defaults_end - mos_vector_defaults = $24, error, "Public RAM vector table"

mos_banner:
    .byte "BBC Computer 32K", 10, 13, 10, 13, 0

mos_irq:
    pha
    txa
    pha
    tsx
    inx
    inx
    inx
    lda $0100,x
    and #$10
    bne @break
    pla
    tax
    pla
    jmp (IRQ1V)
@break:
    cld
    inx
    lda $0100,x
    sec
    sbc #1
    sta ERROR
    inx
    lda $0100,x
    sbc #0
    sta ERROR+1
    pla
    tax
    pla
    cli
    jmp (BRKV)

mos_clock_irq:
    pha
    lda SYS_IFR
    and #$40
    beq @unclaimed
    lda SYS_T1CL
    inc elapsed
    bne @keyboard
    inc elapsed+1
    bne @keyboard
    inc elapsed+2
    bne @keyboard
    inc elapsed+3
    bne @keyboard
    inc elapsed+4
@keyboard:
    jsr mos_poll_escape
    jsr mos_sound_tick
    pla
    rti
@unclaimed:
    pla
    jmp (IRQ2V)

mos_unclaimed_irq:
    pha
    lda #$3f
    sta SYS_IFR
    lda #$7f
    sta USER_IFR
    pla
    rti

mos_cli:
    cld
    jmp dfs_oscli
mos_find:
    cld
    jmp dfs_osfind
mos_bget:
    cld
    jmp dfs_osbget
mos_file:
    cld
    jmp dfs_osfile
mos_unavailable:
    cld
    sec
    rts

mos_osbyte:
    cld
    cmp #15
    beq @empty_buffer
    cmp #119
    beq @close_exec
    cmp #124
    beq @clear
    cmp #125
    beq @set
    cmp #126
    beq @acknowledge
    cmp #130
    beq @address_high
    cmp #131
    beq @page
    cmp #132
    beq @himem
    cmp #134
    beq @cursor
    sec
    rts
@empty_buffer:
    ; Local keyboard input is sampled directly. It has no pending buffer.
    cpx #0
    bne :+
    pha
    jsr mos_silence
    pla
:
    clc
    rts
@close_exec:
    pha
    jsr dfs_cancel
    pla
    clc
    rts
@clear:
    pha
    php
    sei
    lda ESCAPE
    and #$7f
    sta ESCAPE
    plp
    pla
    clc
    rts
@set:
    pha
    php
    sei
    lda ESCAPE
    ora #$80
    sta ESCAPE
    plp
    pla
    clc
    rts
@acknowledge:
    ldx #0
    pha
    php
    sei
    bit ESCAPE
    bpl @acknowledge_done
    lda ESCAPE
    and #$7f
    sta ESCAPE
    jsr mos_silence
    plp
    jsr dfs_cancel
    pla
    ldx #$ff
    clc
    rts
@acknowledge_done:
    plp
    pla
    clc
    rts
@address_high:
    ldx #$ff
    ldy #$ff
    clc
    rts
@page:
    ldx #0
    ldy #$19
    clc
    rts
@himem:
    ldx #0
    ldy last_page
    iny
    clc
    rts
@cursor:
    ldx cursor_x
    ldy cursor_y
    clc
    rts

mos_osword:
    cld
    cmp #7
    beq @check_block
    cmp #3
    bcc @check_block
    sec
    rts
@check_block:
    cpy #>PARAM_START
    bcc mos_bad_parameter
    cpy last_page
    bcc @block_ready
    bne mos_bad_parameter
    cmp #7
    bne @check_short
    cpx #$100-SOUND_BLOCK+1
    bcs mos_bad_parameter
    bcc @block_ready
@check_short:
    cpx #$100-BLOCK_SIZE+1
    bcs mos_bad_parameter
@block_ready:
    stx word_block
    sty word_block+1
    cmp #7
    bne :+
    jmp mos_sound_request
:
    cmp #1
    beq @read_clock
    bcs @write_clock
    jmp mos_read_line
@read_clock:
    php
    sei
    ldy #BLOCK_SIZE-1
@read_byte:
    lda elapsed,y
    sta (word_block),y
    dey
    bpl @read_byte
    plp
    clc
    rts
@write_clock:
    php
    sei
    ldy #BLOCK_SIZE-1
@write_byte:
    lda (word_block),y
    sta elapsed,y
    dey
    bpl @write_byte
    plp
    clc
    rts

; Distinguish an invalid parameter block from a physical Escape (A=&1B).
mos_bad_parameter:
    lda #0
    ldy #0
    sec
    rts

mos_read_line:
    ldy #0
    lda (word_block),y
    sta line_buffer
    iny
    lda (word_block),y
    sta line_buffer+1
    iny
    lda (word_block),y
    sta line_limit
    iny
    lda (word_block),y
    sta line_minimum
    iny
    lda (word_block),y
    sta line_maximum
    cmp line_minimum
    bcc mos_bad_parameter
    lda line_buffer+1
    cmp #>PARAM_START
    bcc mos_bad_parameter
    cmp last_page
    bcc @buffer_ready
    bne mos_bad_parameter
    ; The maximum printable length excludes the trailing carriage return.
    lda line_buffer
    clc
    adc line_limit
    bcs mos_bad_parameter
@buffer_ready:
    lda #0
    sta line_length
@next:
    jsr $ffe0
    bcs @escape
    cmp #13
    beq @return
    cmp #127
    beq @delete
    cmp #21
    beq @delete_all
    cmp line_minimum
    bcc @next
    cmp line_maximum
    bcc @append
    bne @next
@append:
    ldy line_length
    cpy line_limit
    beq @next
    sta (line_buffer),y
    inc line_length
    jsr $ffee
    jmp @next
@delete:
    jsr @erase
    jmp @next
@delete_all:
    jsr @erase
    lda line_length
    bne @delete_all
    jmp @next
@return:
    ldy line_length
    sta (line_buffer),y
    jsr $ffe7
    clc
    rts
@escape:
    ldy line_length
    sec
    rts
@erase:
    lda line_length
    beq @empty
    dec line_length
    lda #127
    jsr $ffee
@empty:
    rts

mos_osrdch:
    cld
    txa
    pha
    tya
    pha
@next:
    jsr mos_poll_escape
    bit ESCAPE
    bmi @escape
    jsr dfs_input
    bcc @done
    jsr mos_keyboard
    bcs @next
@done:
    sta read_value
    pla
    tay
    pla
    tax
    lda read_value
    clc
    rts
@escape:
    pla
    tay
    pla
    tax
    lda #27
    sec
    rts

; A encodes row in bits 4–6 and column in bits 0–3. Mask the transaction so
; a centisecond IRQ cannot leave its Escape coordinates on the selector.
mos_key_state:
    php
    sei
    sta SYS_PA
    lda SYS_PA
    plp
    asl a
    rts

mos_poll_escape:
    php
    sei
    lda #$70
    jsr mos_key_state
    bcc @released
    lda escape_down
    bne @done
    inc escape_down
    lda ESCAPE
    ora #$80
    sta ESCAPE
    bne @done
@released:
    lda #0
    sta escape_down
@done:
    plp
    rts

mos_keyboard:
    ldx #$10
@scan:
    lda mos_key_unshifted,x
    beq @next
    txa
    jsr mos_key_state
    bcs @pressed
@next:
    inx
    bpl @scan
    lda #0
    sta key_previous
    sec
    rts
@pressed:
    cpx key_previous
    bne @new_key
    lda elapsed
    sec
    sbc key_tick
    cmp key_delay
    bcc @none
    lda #KEY_REPEAT
    bne @delay
@new_key:
    stx key_previous
    lda #KEY_DELAY
@delay:
    sta key_delay
    lda elapsed
    sta key_tick
    lda mos_key_unshifted,x
    cmp #$80
    beq @caps_lock
    cmp #$81
    beq @shift_lock
    sta key_value
    lda #0
    jsr mos_key_state
    lda #0
    rol a
    eor key_lock
    sta key_shift
    lda key_value
    cmp #'a'
    bcc @punctuation
    cmp #'z'+1
    bcs @punctuation
    lda #1
    jsr mos_key_state
    lda key_value
    bcs @control
    lda key_caps
    eor key_shift
    beq @plain
    lda key_value
    and #$df
    bne @character
@control:
    and #$1f
    bne @character
@punctuation:
    lda key_shift
    beq @plain
    lda mos_key_shifted,x
    bne @character
@plain:
    lda key_value
@character:
    clc
    rts
@caps_lock:
    lda key_delay
    cmp #KEY_DELAY
    bne @none
    lda key_caps
    eor #1
    sta key_caps
    sec
    rts
@shift_lock:
    lda key_delay
    cmp #KEY_DELAY
    bne @none
    lda key_lock
    eor #1
    sta key_lock
@none:
    sec
    rts

; Public matrix coordinates from the Model B keyboard circuit, with original
; text-mode translation. Zero entries denote unsupported non-text keys.
mos_key_unshifted:
    .res 16, 0
    .byte "q345", 0, "8", 0, "-^", 0
    .res 6, 0
    .byte 0, "wet7i90_", 0
    .res 6, 0
    .byte "12dr6uop[", 0
    .res 6, 0
    .byte $80, "axfyjk@:", 13
    .res 6, 0
    .byte $81, "scghnl;]", 127
    .res 6, 0
    .byte 9, "z vbm,./", 0
    .res 6, 0
    .res 8, 0
    .byte $5c
    .res 7, 0
mos_key_shifted:
    .res 16, 0
    .byte 0, "#$%", 0, "(", 0, "=~", 0
    .res 6, 0
    .byte 0, 0, 0, 0, "'", 0, ")", 0, 0, 0
    .res 6, 0
    .byte "!", $22, 0, 0, "&", 0, 0, 0, "{", 0
    .res 6, 0
    .res 8, 0
    .byte "*"
    .res 7, 0
    .res 7, 0
    .byte "+}"
    .res 7, 0
    .res 6, 0
    .byte "<>?"
    .res 7, 0
    .res 8, 0
    .byte "|"
    .res 7, 0
.assert mos_key_shifted - mos_key_unshifted = $80, error, "Unshifted keyboard matrix coverage"
.assert * - mos_key_shifted = $80, error, "Shifted keyboard matrix coverage"

mos_osasci:
    cmp #13
    beq mos_osnewl
    jmp $ffee
mos_osnewl:
    lda #10
    jsr $ffee
    lda #13
    jmp $ffee

mos_oswrch:
    cld
    sta vdu_char
    pha
    txa
    pha
    tya
    pha
    jsr mos_vdu
    pla
    tay
    pla
    tax
    pla
    rts

mos_vdu:
    ldx vdu_args
    beq @command
    ldy vdu_command
    lda mos_control_args,y
    sec
    sbc vdu_args
    tay
    lda vdu_char
    sta vdu_params,y
    dex
    stx vdu_args
    bne @ignore
    lda vdu_command
    cmp #22
    beq @mode
    cmp #18
    bne :+
    jmp mos_bitmap_gcol
:
    cmp #19
    bne :+
    jmp mos_bitmap_vdu_palette
:
    cmp #25
    bne :+
    jmp mos_bitmap_plot
:
    cmp #27
    bne :+
    jmp mos_put_cell
:
    cmp #31
    beq @position
    rts
@mode:
    lda vdu_params
    and #$7f
    cmp #4
    bne :+
    jmp mos_mode4
:
    cmp #7
    bne @ignore
    jmp mos_mode7
@position:
    lda vdu_params
    cmp #COLUMNS
    bcs @ignore
    ldx vdu_params+1
    cpx text_rows
    bcs @ignore
    sta cursor_x
    stx cursor_y
@ignore:
    rts
@command:
    lda vdu_char
    ; Only low bytes are VDU controls. MODE 7 cells can carry bit 7.
    cmp #127
    bne :+
    jmp mos_delete_cell
:
    cmp #32
    bcc :+
    jmp mos_put_cell
:
    sta vdu_command
    tax
    lda mos_control_args,x
    sta vdu_args
    txa
    asl a
    tax
    lda mos_control_targets,x
    sta vdu_target
    lda mos_control_targets+1,x
    sta vdu_target+1
    jmp (vdu_target)

mos_control_args:
    .byte 0, 1, 0, 0, 0, 0, 0, 0
    .byte 0, 0, 0, 0, 0, 0, 0, 0
    .byte 0, 1, 2, 5, 0, 0, 1, 9
    .byte 8, 5, 0, 1, 4, 4, 0, 2
mos_control_targets:
    .word mos_no_control, mos_no_control, mos_no_control, mos_no_control
    .word mos_no_control, mos_no_control, mos_no_control, mos_no_control
    .word mos_cursor_left, mos_cursor_right, mos_cursor_down, mos_cursor_up
    .word mos_clear, mos_carriage_return, mos_no_control, mos_no_control
    .word mos_clg, mos_no_control, mos_no_control, mos_no_control
    .word mos_no_control, mos_no_control, mos_no_control, mos_no_control
    .word mos_no_control, mos_no_control, mos_no_control, mos_no_control
    .word mos_no_control, mos_no_control, mos_home, mos_no_control
mos_no_control:
    rts

mos_cell:
    ldx cursor_y
    lda mos_row_low,x
    sta screen_addr
    lda mos_row_high,x
    sta screen_addr+1
    ldy cursor_x
    rts
mos_put_cell:
    lda screen_mode
    cmp #4
    bne :+
    lda vdu_char
    jsr mos_bitmap_character
    jmp mos_cursor_right
:
    jsr mos_cell
    lda vdu_char
    sta (screen_addr),y
    jmp mos_cursor_right
mos_delete_cell:
    jsr mos_cursor_left
    bcc mos_no_control
    lda screen_mode
    cmp #4
    bne :+
    lda #' '
    jmp mos_bitmap_character
:
    jsr mos_cell
    lda #' '
    sta (screen_addr),y
    rts
mos_cursor_left:
    lda cursor_x
    bne @left
    lda cursor_y
    beq @top_left
    dec cursor_y
    lda #COLUMNS
    sta cursor_x
@left:
    dec cursor_x
    sec
    rts
@top_left:
    clc
    rts
mos_cursor_right:
    inc cursor_x
    lda cursor_x
    cmp #COLUMNS
    bcc mos_no_control
    lda #0
    sta cursor_x
mos_cursor_down:
    lda cursor_y
    clc
    adc #1
    cmp text_rows
    beq mos_scroll
    inc cursor_y
    rts
mos_cursor_up:
    lda cursor_y
    beq mos_no_control
    dec cursor_y
    rts
mos_home:
    lda #0
    sta cursor_y
mos_carriage_return:
    lda #0
    sta cursor_x
    rts

mos_scroll:
    lda screen_mode
    cmp #4
    bne :+
    jmp mos_bitmap_scroll
:
    ldx #0
@page0:
    lda SCREEN+COLUMNS,x
    sta SCREEN,x
    inx
    bne @page0
@page1:
    lda SCREEN+$100+COLUMNS,x
    sta SCREEN+$100,x
    inx
    bne @page1
@page2:
    lda SCREEN+$200+COLUMNS,x
    sta SCREEN+$200,x
    inx
    bne @page2
@tail:
    lda SCREEN+$300+COLUMNS,x
    sta SCREEN+$300,x
    inx
    cpx #COLUMNS*(ROWS-1)-$300
    bne @tail
    lda #' '
    ldx #COLUMNS-1
@blank:
    sta SCREEN+COLUMNS*(ROWS-1),x
    dex
    bpl @blank
    rts

mos_clear:
    lda screen_mode
    cmp #4
    bne :+
    jsr mos_bitmap_clear
    jmp mos_home
:
    lda #' '
    ldx #0
@pages:
    sta SCREEN,x
    sta SCREEN+$100,x
    sta SCREEN+$200,x
    inx
    bne @pages
@tail:
    sta SCREEN+$300,x
    inx
    cpx #COLUMNS*ROWS-$300
    bne @tail
    jmp mos_home
mos_mode7:
    lda #7
    sta screen_mode
    lda #ROWS
    sta text_rows
    lda #>(SCREEN-1)
    sta last_page
    ldx #0
@register:
    stx CRTC_ADDR
    lda mos_crtc,x
    sta CRTC_DATA
    inx
    cpx #mos_crtc_end - mos_crtc
    bne @register
    lda #$4b ; Teletext enabled, 1 MHz CRTC clock.
    sta VIDEO_ULA
    jmp mos_clear

; 312 lines per field approximation, 40 by 25 character cells, raw screen
; data starting at &7C00 through the Model B teletext address multiplexer.
mos_crtc:
    .byte 63, COLUMNS, 51, $24, 30, 2, ROWS, 28, 3, 18, $20, 9, $28, 0, 0, 0
mos_crtc_end:
mos_row_low:
.repeat ROWS, row
    .byte <(SCREEN + row*COLUMNS)
.endrepeat
mos_row_high:
.repeat ROWS, row
    .byte >(SCREEN + row*COLUMNS)
.endrepeat

.include "mos-bitmap.inc"
.include "mos-sound.inc"

.segment "MOSVEC"

mos_vectors:
    .res $ce - (* - mos_vectors), $ff
    jmp (FINDV) ; &FFCE
    jmp (GBPBV) ; &FFD1
    jmp (BPUTV) ; &FFD4
    jmp (BGETV) ; &FFD7
    jmp (ARGSV) ; &FFDA
    jmp (FILEV) ; &FFDD
    jmp (RDCHV) ; &FFE0
    jmp mos_osasci ; &FFE3
    .res 1, $ff
    jmp mos_osnewl ; &FFE7
    .res 4, $ff
    jmp (WRCHV) ; &FFEE
    jmp (WORDV) ; &FFF1
    jmp (BYTEV) ; &FFF4
    jmp (CLIV) ; &FFF7
.assert * - mos_vectors = $fa, error, "Public MOS vector positions"
    .word dfs_nmi, mos_reset, mos_irq
.assert * - mos_vectors = $100, error, "Hardware vector page size"
