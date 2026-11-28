; SPDX-License-Identifier: Apache-2.0
; Original MODE 4 display and plotting routines. The Model B layout, CRTC and
; logical graphics coordinate units are from the BBC User Guide and Advanced
; User Guide, Appendix F. Plotting is bounded to the visible full-screen window.

plot_x       = $0230 ; current pixel X, little-endian
plot_y       = $0232 ; current pixel Y, top-origin
plot_to_x    = $0233 ; endpoint X
plot_to_y    = $0235 ; endpoint Y
plot_dx      = $0236 ; abs(delta X), little-endian
plot_dy      = $0238 ; abs(delta Y)
plot_x_step  = $0239 ; +1 or -1
plot_y_step  = $023a ; +1 or -1
plot_error   = $023b ; signed accumulator
plot_ink     = $023d ; logical foreground, 0 or 1
bitmap_aux   = $023e ; scratch owned by the active display operation

mos_mode4:
    ; Check before changing hardware, cursor state or framebuffer, no matter
    ; which caller supplied the final byte of the VDU 22 mode packet.
    lda BASIC_HEAP_ARMED
    cmp #BASIC_HEAP_MARKER
    bne @select
    lda BASIC_HEAP_TOP+1
    cmp #>BITMAP
    bcc @select
    bne @denied
    lda BASIC_HEAP_TOP
    cmp #<BITMAP
    bne @denied
@select:
    lda #4
    sta screen_mode
    lda #BITMAP_ROWS
    sta text_rows
    lda #>(BITMAP-1)
    sta last_page

    lda #4
    sta SYS_PB ; IC32 Q4 clear.
    lda #13
    sta SYS_PB ; IC32 Q5 set (MODE 4/5 wrap at &5800).
    ldx #0
@register:
    stx CRTC_ADDR
    lda mos_bitmap_crtc,x
    sta CRTC_DATA
    inx
    cpx #16
    bne @register
    lda #$08
    sta VIDEO_ULA
    ldx #0
    txa
    jsr mos_bitmap_palette
    ldx #1
    lda #7
    jsr mos_bitmap_palette
    lda #1
    sta plot_ink
    jsr mos_clg
    jmp mos_home
@denied:
    lda #1
    sta MOS_MODE_DENIED
    rts

; CRTC one-megahertz source, 40 displayed 8-pixel cells and 32 rows.
mos_bitmap_crtc:
    .byte 63, COLUMNS, 49, $24, 38, 0, BITMAP_ROWS, 34, 1, 7, $67, 8, $0b, 0, 0, 0

mos_bitmap_vdu_palette:
    lda screen_mode
    cmp #4
    bne @ignored
    ldx vdu_params
    cpx #2
    bcs @ignored
    lda vdu_params+1
    cmp #8
    bcc mos_bitmap_palette
@ignored:
    rts

; A: physical RGB, X: one-bit logical colour. Populate all eight aliases
; per logical colour because one bit drives the high tap of the video ULA.
mos_bitmap_palette:
    eor #7
    sta bitmap_aux
    txa
    asl a
    asl a
    asl a
    tax
@entry:
    txa
    asl a
    asl a
    asl a
    asl a
    ora bitmap_aux
    sta VIDEO_ULA+1
    inx
    txa
    and #7
    bne @entry
    rts

mos_bitmap_gcol:
    lda screen_mode
    cmp #4
    bne @ignored
    lda vdu_params ; Only overwrite graphics actions are supported.
    bne @ignored
    lda vdu_params+1
    cmp #2
    bcs @ignored
    sta plot_ink
@ignored:
    rts

mos_clg:
    lda screen_mode
    cmp #4
    bne @ignored
    lda #0
    sta plot_x
    sta plot_x+1
    lda #255
    sta plot_y ; Public graphics origin is the bottom left.
    jmp mos_bitmap_clear
@ignored:
    rts

mos_bitmap_clear:
    lda #0
    sta screen_addr
    lda #>BITMAP
    sta screen_addr+1
    ldy #0
@page:
    lda #0
@byte:
    sta (screen_addr),y
    iny
    bne @byte
    inc screen_addr+1
    lda screen_addr+1
    cmp #$80
    bne @page
    rts

mos_bitmap_scroll:
    lda #<BITMAP
    sta screen_addr
    lda #>BITMAP
    sta screen_addr+1
    lda #<(BITMAP+COLUMNS*8)
    sta bitmap_src
    lda #>(BITMAP+COLUMNS*8)
    sta bitmap_src+1
    ldx #>(COLUMNS*8*(BITMAP_ROWS-1))
    ldy #0
@page:
    lda (bitmap_src),y
    sta (screen_addr),y
    iny
    bne @page
    inc bitmap_src+1
    inc screen_addr+1
    dex
    bne @page
@tail:
    lda (bitmap_src),y
    sta (screen_addr),y
    iny
    cpy #<(COLUMNS*8*(BITMAP_ROWS-1))
    bne @tail
    ; Blank the final character row only.
    lda #0
@blank_tail:
    sta (screen_addr),y
    iny
    bne @blank_tail
    ldy #0
    inc screen_addr+1
@blank_last_page:
    sta (screen_addr),y
    iny
    bne @blank_last_page
    rts

; One independently drawn glyph in the MODE 4 text cell, A is the byte.
mos_bitmap_character:
    and #$7f
    cmp #32
    bcs :+
    lda #32
:
    sec
    sbc #32
    tax
    asl a
    asl a
    asl a
    clc
    adc #<mos_bitmap_glyphs
    sta bitmap_src
    txa
    php
    lsr a
    lsr a
    lsr a
    lsr a
    lsr a
    plp
    adc #>mos_bitmap_glyphs
    sta bitmap_src+1

    lda cursor_x
    asl a
    asl a
    asl a
    sta screen_addr
    lda #0
    rol a
    sta screen_addr+1
    ldx cursor_y
    lda screen_addr
    clc
    adc mos_bitmap_row_low,x
    sta screen_addr
    lda screen_addr+1
    adc mos_bitmap_row_high,x
    sta screen_addr+1
    ldy #7
@scan:
    lda (bitmap_src),y
    sta (screen_addr),y
    dey
    bpl @scan
    rts

mos_bitmap_plot:
    lda screen_mode
    cmp #4
    bne @ignored
    lda vdu_params
    cmp #4
    beq @position
    cmp #5
    beq @position
    cmp #69
    bne @ignored
@position:
    lda vdu_params+2
    cmp #5 ; X outside unsigned public 0..1279.
    bcs @ignored
    lda vdu_params+4
    cmp #4 ; Y outside unsigned public 0..1023.
    bcs @ignored
    sta bitmap_aux
    lda vdu_params+1
    sta plot_to_x
    lda vdu_params+2
    sta plot_to_x+1
    lsr plot_to_x+1
    ror plot_to_x
    lsr plot_to_x+1
    ror plot_to_x
    lda vdu_params+3
    lsr bitmap_aux
    ror a
    lsr bitmap_aux
    ror a
    eor #$ff
    sta plot_to_y
    lda vdu_params
    cmp #5
    bne @move
    jmp mos_bitmap_line
@move:
    tax
    lda plot_to_x
    sta plot_x
    lda plot_to_x+1
    sta plot_x+1
    lda plot_to_y
    sta plot_y
    cpx #69
    bne @ignored
    jmp mos_bitmap_pixel
@ignored:
    rts

mos_bitmap_pixel:
    lda plot_y
    lsr a
    lsr a
    lsr a
    tax
    lda plot_x
    and #$f8
    sta screen_addr
    lda plot_y
    and #7
    ora screen_addr
    clc
    adc mos_bitmap_row_low,x
    sta screen_addr
    lda plot_x+1
    adc mos_bitmap_row_high,x
    sta screen_addr+1
    lda plot_x
    and #7
    tax
    ldy #0
    lda plot_ink
    beq @erase
    lda mos_bitmap_masks,x
    ora (screen_addr),y
    sta (screen_addr),y
    rts
@erase:
    lda mos_bitmap_masks,x
    eor #$ff
    and (screen_addr),y
    sta (screen_addr),y
    rts

; Integer Bresenham. Both endpoints were validated; at most 320 pixels are
; written, including endpoints, for a single bounded line operation.
mos_bitmap_line:
    lda #1
    sta plot_x_step
    sta plot_y_step
    lda plot_to_x
    sec
    sbc plot_x
    sta plot_dx
    lda plot_to_x+1
    sbc plot_x+1
    sta plot_dx+1
    bcs @distance_y
    dec plot_x_step
    dec plot_x_step
    lda #0
    sec
    sbc plot_dx
    sta plot_dx
    lda #0
    sbc plot_dx+1
    sta plot_dx+1
@distance_y:
    lda plot_to_y
    sec
    sbc plot_y
    bcs @save_y
    dec plot_y_step
    dec plot_y_step
    eor #$ff
    clc
    adc #1
@save_y:
    sta plot_dy
    lda plot_dx+1
    bne @horizontal
    lda plot_dx
    cmp plot_dy
    bcc mos_bitmap_steep
@horizontal:
    lda plot_dx+1
    lsr a
    sta plot_error+1
    lda plot_dx
    ror a
    sta plot_error
@pixel:
    jsr mos_bitmap_pixel
    lda plot_x
    cmp plot_to_x
    bne @step
    lda plot_x+1
    cmp plot_to_x+1
    beq mos_bitmap_line_done
@step:
    jsr mos_bitmap_step_x
    lda plot_error
    sec
    sbc plot_dy
    sta plot_error
    lda plot_error+1
    sbc #0
    sta plot_error+1
    bpl @pixel
    jsr mos_bitmap_step_y
    lda plot_error
    clc
    adc plot_dx
    sta plot_error
    lda plot_error+1
    adc plot_dx+1
    sta plot_error+1
    jmp @pixel

mos_bitmap_steep:
    lda #0
    sta plot_error+1
    lda plot_dy
    lsr a
    sta plot_error
@pixel:
    jsr mos_bitmap_pixel
    lda plot_y
    cmp plot_to_y
    beq mos_bitmap_line_done
    jsr mos_bitmap_step_y
    lda plot_error
    sec
    sbc plot_dx
    sta plot_error
    lda plot_error+1
    sbc #0
    sta plot_error+1
    bpl @pixel
    jsr mos_bitmap_step_x
    lda plot_error
    clc
    adc plot_dy
    sta plot_error
    lda plot_error+1
    adc #0
    sta plot_error+1
    jmp @pixel
mos_bitmap_line_done:
    rts
mos_bitmap_step_x:
    lda plot_x_step
    bmi @left
    inc plot_x
    bne @done
    inc plot_x+1
@done:
    rts
@left:
    lda plot_x
    bne @low
    dec plot_x+1
@low:
    dec plot_x
    rts
mos_bitmap_step_y:
    lda plot_y
    clc
    adc plot_y_step
    sta plot_y
    rts

mos_bitmap_masks:
    .byte $80, $40, $20, $10, 8, 4, 2, 1
mos_bitmap_row_low:
.repeat BITMAP_ROWS, row
    .byte <(BITMAP + row*COLUMNS*8)
.endrepeat
mos_bitmap_row_high:
.repeat BITMAP_ROWS, row
    .byte >(BITMAP + row*COLUMNS*8)
.endrepeat

mos_bitmap_glyphs:
    .incbin "bitmap-glyphs.bin"
.assert * - mos_bitmap_glyphs = 96*8, error, "MODE 4 glyph table size"
