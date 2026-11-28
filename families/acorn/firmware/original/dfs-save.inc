; OSFILE A=0. Retain old catalogue and data until the final paired
; catalogue write. The 8271 working-copy model commits the complete write
; command, so neither of its catalogue sectors can become visible alone.
save_old_entry = file_flags
save_sectors   = copy_count
save_start     = load_addr
save_upper     = end_address
save_lower     = exec_addr

save_file:
    ; A live read handle references a sector extent that SAVE could release.
    lda channel_open
    bne save_error
    ldy #0
    jsr parse_name
    bcs save_error
    jsr save_memory_range
    bcs save_error
    jsr read_catalogue
    bcs save_error
    jsr find_save_entry
    bcs save_error
    jsr choose_save_extent
    bcs save_error
    jsr copy_to_disc
    bcs save_error
    jsr revise_catalogue
    lda #0
    sta lba
    sta lba+1
    lda #2
    jsr write_sectors
    lda #0
    rts

save_error:
    lda #0
    sec
    rts

save_memory_range:
    ; This single-processor profile uses zero-extended 16-bit OSFILE fields.
    ldy #4
    lda (block),y
    iny
    ora (block),y
    ldy #8
    ora (block),y
    iny
    ora (block),y
    ldy #12
    ora (block),y
    iny
    ora (block),y
    ldy #16
    ora (block),y
    iny
    ora (block),y
    bne @bad
    ldy #15
    lda (block),y
    cmp #$30
    bcc @subtract
    bne @bad
    dey
    lda (block),y
    bne @bad
@subtract:
    sec
    ldy #14
    lda (block),y
    ldy #10
    sbc (block),y
    sta file_length
    ldy #15
    lda (block),y
    ldy #11
    sbc (block),y
    bcc @bad
    sta file_length+1
    ora file_length
    beq @bad
    lda (block),y
    cmp #$19
    bcc @bad
    clc
    rts
@bad:
    sec
    rts

; Find a replacement only by the full padded, case-insensitive DFS name.
find_save_entry:
    lda #0
    sta entry
    sta save_old_entry
@next:
    lda entry
    cmp entry_limit
    beq @new
    clc
    adc #8
    sta entry
    tax
    lda catalogue+7,x
    and #$7f
    cmp #'$'
    bne @next
    ldy #0
@name:
    lda catalogue,x
    jsr upper_case
    cmp name_buffer,y
    bne @next
    inx
    iny
    cpy #7
    bne @name
    lda catalogue,x
    bmi @bad
    lda entry
    sta save_old_entry
    clc
    rts
@new:
    lda entry_limit
    cmp #248
    bcs @bad
    clc
    rts
@bad:
    sec
    rts

; Scan the sorted, descending catalogue once. Each candidate gap is between
; the end of the current file and the start of the previous one. Validate
; even after a suitable gap is found so a malformed later extent is rejected.
choose_save_extent:
    lda file_length
    cmp #1
    lda file_length+1
    adc #0
    sta save_sectors
    lda #0
    sta save_start
    sta save_start+1
    lda #$20                 ; 800 sectors
    sta save_upper
    lda #3
    sta save_upper+1
    ldx #0
@scan:
    cpx entry_limit
    beq @last_gap
    txa
    clc
    adc #8
    tax
    lda metadata+6,x
    and #3
    sta lba+1
    lda metadata+7,x
    sta lba
    lda lba+1
    bne @length
    lda lba
    cmp #2
    bcc @bad
@length:
    lda metadata+4,x
    cmp #1                   ; Round a nonzero trailing byte up to a sector.
    lda metadata+5,x
    adc lba
    sta save_lower
    lda metadata+6,x
    and #$30
    php
    lsr a
    lsr a
    lsr a
    lsr a
    plp
    adc lba+1
    sta save_lower+1
    jsr consider_gap
    bcs @bad
    lda lba
    sta save_upper
    lda lba+1
    sta save_upper+1
    jmp @scan
@last_gap:
    lda #2
    sta save_lower
    lda #0
    sta save_lower+1
    jsr consider_gap
    bcs @bad
    lda save_start
    ora save_start+1
    beq @bad
    clc
    rts
@bad:
    sec
    rts

consider_gap:
    sec
    lda save_upper
    sbc save_lower
    tay
    lda save_upper+1
    sbc save_lower+1
    bcc @return              ; Extents overlap or escape the disc geometry.
    bne @enough
    cpy save_sectors
    bcc @no_gap
@enough:
    lda save_start
    ora save_start+1
    bne @no_gap
    lda save_lower
    sta save_start
    lda save_lower+1
    sta save_start+1
@no_gap:
    clc
@return:
    rts

copy_to_disc:
    lda save_start
    sta lba
    lda save_start+1
    sta lba+1
    ldy #10
    lda (block),y
    sta destination
    iny
    lda (block),y
    sta destination+1
    lda file_length+1
    sta save_sectors
@page:
    lda save_sectors
    beq @tail
    ldy #0
@full:
    lda (destination),y
    sta sector_buffer,y
    iny
    bne @full
    lda #1
    jsr write_sectors
    bcs @return
    inc destination+1
    inc lba
    bne @next
    inc lba+1
@next:
    dec save_sectors
    jmp @page
@tail:
    lda file_length
    beq @done
    ldy #0
@part:
    lda (destination),y
    sta sector_buffer,y
    iny
    cpy file_length
    bne @part
    lda #0
@pad:
    sta sector_buffer,y
    iny
    bne @pad
    lda #1
    jmp write_sectors
@done:
    clc
@return:
    rts

revise_catalogue:
    ldx save_old_entry
    beq @insert
@remove:
    cpx entry_limit
    beq @removed
    lda catalogue+8,x
    sta catalogue,x
    lda metadata+8,x
    sta metadata,x
    inx
    bne @remove
@removed:
    lda entry_limit
    sec
    sbc #8
    sta entry_limit
@insert:
    ldx #8
@slot:
    cpx entry_limit
    beq @compare
    bcs @shift
@compare:
    lda metadata+7,x
    cmp save_start
    lda metadata+6,x
    and #3
    sbc save_start+1
    bcc @shift
    txa
    clc
    adc #8
    tax
    bne @slot
@shift:
    stx entry
    lda entry_limit
    clc
    adc #7
    tay
@move:
    cpy entry
    bcc @name
    lda catalogue,y
    sta catalogue+8,y
    lda metadata,y
    sta metadata+8,y
    dey
    jmp @move
@name:
    ldy #0
@letter:
    lda name_buffer,y
    sta catalogue,x
    inx
    iny
    cpy #7
    bne @letter
    lda #'$'
    sta catalogue,x
    ldx entry
    ldy #2
    lda (block),y
    sta metadata,x
    iny
    lda (block),y
    sta metadata+1,x
    ldy #6
    lda (block),y
    sta metadata+2,x
    iny
    lda (block),y
    sta metadata+3,x
    lda file_length
    sta metadata+4,x
    lda file_length+1
    sta metadata+5,x
    lda save_start+1
    sta metadata+6,x
    lda save_start
    sta metadata+7,x
    lda entry_limit
    clc
    adc #8
    sta metadata+5
    sed
    clc
    lda metadata+4
    adc #1
    cld
    sta metadata+4
    rts
