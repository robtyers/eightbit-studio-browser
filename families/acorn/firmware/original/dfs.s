; Original filing services for the Model B development firmware.
; Public interfaces: BBC Microcomputer System User Guide, chapter 43;
; catalogue geometry: Acorn DFS User Guide, chapter 12.
; The guest uses the Intel 8271's non-DMA transfer interface.

.setcpu "6502"
.export dfs_reset, dfs_cancel, dfs_boot, dfs_input, dfs_nmi
.export dfs_oscli, dfs_osfind, dfs_osbget, dfs_osfile, dfs_load_basic

.segment "MOS"

name_ptr    = $40
destination = $42
end_address = $44
file_length = $46
lba         = $48
track       = $4a
sector      = $4b
entry       = $4c
entry_limit = $4d
load_addr   = $4e
exec_addr   = $50
block       = $52
name_delimiter = $54
exec_pos    = $55
exec_count  = $56
dma_index   = $57
dma_result  = $58
dma_done    = $59
dma_full    = $5a
file_flags  = $5b
name_offset = $5c
command_idx = $5d
block_op    = $5e
copy_count  = $5f
dma_write_pages = name_offset ; 0 reads, 1 payload write, 2 catalogue write

catalogue   = $0400
metadata    = $0500
exec_buffer = $0600
exec_max    = $f0
channel_open = $06f0
channel_lba  = $06f1
channel_left = $06f3
channel_pos  = $06f5
cached_lba   = $06f6
cache_valid  = $06f8
name_buffer  = $06f9
sector_buffer = $0700

fdc_status  = $fe80
fdc_result  = $fe81
fdc_reset   = $fe82
fdc_data    = $fe84
osnewl      = $ffe7
oswrch      = $ffee

dfs_reset:
    lda #0
    sta exec_pos
    sta exec_count
    sta channel_open
    sta cache_valid
    sta dma_done
    sta dma_write_pages
    rts

dfs_cancel:
    lda #0
    sta exec_count
    rts

; Mark a transfer complete only after the last data byte and result.
dfs_nmi:
    pha
    txa
    pha
    lda fdc_status
    and #$04
    beq @result
    ldx dma_index
    lda dma_write_pages
    beq @read
    cmp #1
    beq @payload
    lda dma_full
    beq @catalogue
    lda metadata,x
    jmp @write
@catalogue:
    lda catalogue,x
    jmp @write
@payload:
    lda sector_buffer,x
@write:
    sta fdc_data
    jmp @next
@read:
    lda fdc_data
    sta sector_buffer,x
@next:
    lda #0
    sta cache_valid
    inc dma_index
    bne @exit
    inc dma_full
    bne @exit
@result:
    lda fdc_status
    and #$10
    beq @exit
    lda fdc_result
    sta dma_result
    lda #$ff
    sta dma_done
@exit:
    pla
    tax
    pla
    rti

; Load one sector into the shared staging buffer, preserving the requested LBA.
; Other registers are volatile. Return carry set on a failed or partial read.
read_sector:
    lda cache_valid
    beq @position
    lda cached_lba
    cmp lba
    bne @position
    lda cached_lba+1
    cmp lba+1
    bne @position
    clc
    rts
@position:
    lda #0
    sta dma_write_pages
    jsr transfer_sectors
    bcs @return
    lda lba
    sta cached_lba
    lda lba+1
    sta cached_lba+1
    lda #1
    sta cache_valid
@return:
    rts

write_sectors:
    sta dma_write_pages
    jsr transfer_sectors
    lda #0
    sta dma_write_pages
    rts

transfer_sectors:
    lda #0
    sta cache_valid
    lda lba+1
    cmp #3
    bcc @compute
    bne @error
    lda lba
    cmp #$20
    bcs @error
@compute:
    lda lba
    ldy lba+1
    ldx #0
@divide:
    cpy #0
    bne @subtract
    cmp #10
    bcc @chs
@subtract:
    sec
    sbc #10
    bcs @next
    dey
@next:
    inx
    bne @divide
@error:
    sec
    rts
@chs:
    sta sector
    stx track
    lda #0
    sta dma_index
    sta dma_done
    sta dma_full
    ; A polled status clears an earlier drive-not-ready result.
    lda #$6c
    sta fdc_status
    lda fdc_result
    lda #$3a
    sta fdc_status
    lda #$17
    sta fdc_result
    lda #$c1
    sta fdc_result
    lda dma_write_pages
    beq @read
    lda #$4b
    bne @issue
@read:
    lda #$53
@issue:
    sta fdc_status
    lda track
    sta fdc_result
    lda sector
    sta fdc_result
    lda dma_write_pages
    bne @count
    lda #1
@count:
    ora #$20
    sta fdc_result
    ldx #0
    ldy #0
@wait:
    bit dma_done
    bmi @complete
    dey
    bne @wait
    dex
    bne @wait
    lda #1
    sta fdc_reset
    nop
    nop
    nop
    lda #0
    sta fdc_reset
    sec
    rts
@complete:
    lda dma_result
    bne @error
    lda dma_write_pages
    bne @compare
    lda #1
@compare:
    cmp dma_full
    bne @error
    lda dma_index
    bne @error
    clc
    rts

read_catalogue:
    lda #0
    sta lba
    sta lba+1
    jsr read_sector
    bcs @return
    ldx #0
@names:
    lda sector_buffer,x
    sta catalogue,x
    inx
    bne @names
    inc lba
    jsr read_sector
    bcs @return
    ldx #0
@details:
    lda sector_buffer,x
    sta metadata,x
    inx
    bne @details
    lda metadata+7
    cmp #$20
    bne @invalid
    lda metadata+6
    and #$03
    cmp #3
    bne @invalid
    lda metadata+5
    and #7
    bne @invalid
    lda metadata+5
    sta entry_limit
    clc
@return:
    rts
@invalid:
    sec
    rts

; Parse one default-directory filename at name_ptr+Y; padding compares exactly
; against the seven bytes in an entry. Only the studio's '$' directory is used.
parse_name:
    jsr skip_spaces
    bcs @bad
    cmp #'$'
    bne @start
    iny
    lda (name_ptr),y
    cmp #'.'
    bne @bad
    iny
@start:
    ldx #0
    lda (name_ptr),y
    cmp #'"'
    bne @bare
    iny
    lda #'"'
    bne @delimiter
@bare:
    lda #$0d
@delimiter:
    sta name_delimiter
@get:
    cpy #$80
    bcs @bad
    lda (name_ptr),y
    cmp name_delimiter
    beq @end
    cmp #' '+1
    bcc @space
    cmp #$7f
    bcs @bad
    cpx #7
    bcs @bad
    jsr upper_case
    sta name_buffer,x
    inx
    iny
    bne @get
@space:
    cmp #' '
    bne @bad
    lda name_delimiter
    cmp #$0d
    bne @bad
    beq @finish
@end:
    cmp #'"'
    bne @finish
    iny
    lda (name_ptr),y
    cmp #$0d
    beq @finish
    cmp #' '
    bne @bad
@finish:
    cpx #0
    beq @bad
    jsr skip_spaces
    bcs @bad
    cmp #$0d
    bne @bad
    lda #' '
@pad:
    cpx #7
    beq @good
    sta name_buffer,x
    inx
    bne @pad
@good:
    clc
    rts
@bad:
    sec
    rts

skip_spaces:
    cpy #$80
    bcs @return
    lda (name_ptr),y
    cmp #' '
    bne @done
    iny
    bne skip_spaces
@done:
    clc
@return:
    rts

upper_case:
    cmp #'a'
    bcc @done
    cmp #'z'+1
    bcs @done
    and #$df
@done:
    rts

find_file:
    jsr parse_name
    bcs find_failed
    jsr read_catalogue
    bcs find_failed
search_catalogue:
    lda #0
    sta entry
@next:
    lda entry
    cmp entry_limit
    beq find_failed
    clc
    adc #8
    sta entry
    tax
    lda catalogue+7,x
    and #$7f
    cmp #'$'
    bne @next
    ldy #0
@match:
    lda catalogue,x
    and #$7f
    jsr upper_case
    cmp name_buffer,y
    bne @next
    inx
    iny
    cpy #7
    bne @match
    ldx entry
    jmp file_details
find_failed:
    sec
    rts

file_details:
    lda metadata+6,x
    and #$fc               ; No 18-bit lengths or addresses in this profile.
    bne @bad
    lda metadata+4,x
    sta file_length
    lda metadata+5,x
    sta file_length+1
    cmp #$17
    bcc @nonempty
    bne @bad
    lda file_length
    bne @bad
    lda file_length+1
@nonempty:
    ora file_length
    beq @bad
    lda metadata+6,x
    and #3
    sta lba+1
    lda metadata+7,x
    sta lba
    lda lba+1
    bne @extent
    lda lba
    cmp #2
    bcc @bad
@extent:
    lda file_length
    cmp #1                 ; Carry adds the partial final sector, if any.
    lda file_length+1
    adc lba
    tay
    lda lba+1
    adc #0
    cmp #3
    bcc @addresses
    bne @bad
    cpy #$21               ; End-exclusive LBA must be at most 800.
    bcs @bad
@addresses:
    lda metadata,x
    sta load_addr
    lda metadata+1,x
    sta load_addr+1
    lda metadata+2,x
    sta exec_addr
    lda metadata+3,x
    sta exec_addr+1
    lda catalogue+7,x
    and #$80
    sta file_flags
    clc
    rts
@bad:
    sec
    rts

; Check the entire destination before writing the first byte.
load_user:
    jsr validate_destination
    bcs @bad
    jmp copy_file
@bad:
    rts

validate_destination:
    lda destination+1
    cmp #$19
    bcc @bad
    cmp #$30
    bcs @bad
    clc
    lda destination
    adc file_length
    sta end_address
    lda destination+1
    adc file_length+1
    sta end_address+1
    cmp #$30
    bcc @ok
    bne @bad
    lda end_address
    beq @ok
@bad:
    sec
    rts
@ok:
    clc
    rts

; Copy by sectors, including a possible partial final sector. end_address is
; independent so BASIC receives the exact end even though destination advances.
copy_file:
    lda file_length+1
    sta copy_count
@page:
    lda copy_count
    beq @tail
    jsr read_sector
    bcs @return
    ldy #0
@all:
    lda sector_buffer,y
    sta (destination),y
    iny
    bne @all
    inc destination+1
    inc lba
    bne @continue
    inc lba+1
@continue:
    dec copy_count
    bne @page
@tail:
    lda file_length
    beq @ok
    jsr read_sector
    bcs @return
    ldy #0
@part:
    lda sector_buffer,y
    sta (destination),y
    iny
    cpy file_length
    bne @part
@ok:
    clc
@return:
    rts

dfs_boot:
    cld
    jsr read_catalogue
    bcs @bad
    lda metadata+6
    and #$30
    cmp #$30
    bne @return
    ldx #<boot_name
    ldy #>boot_name
    stx name_ptr
    sty name_ptr+1
    ldy #0
    jsr parse_name
    bcs @bad
    jsr search_catalogue
    bcs @bad
    jsr queue_exec
    bcs @bad
@return:
    rts
@bad:
    jmp print_file_error

dfs_input:
    ldx exec_pos
    cpx exec_count
    bcs @empty
    lda exec_buffer,x
    inc exec_pos
    clc
    rts
@empty:
    sec
    rts

queue_exec:
    lda file_length+1
    bne @bad
    lda file_length
    cmp #exec_max+1
    bcs @bad
    jsr read_sector
    bcs @bad
    ldx #0
@validate:
    lda sector_buffer,x
    cmp #$0d
    beq @next
    cmp #' '
    bcc @bad
    cmp #$7f
    bcs @bad
@next:
    inx
    cpx file_length
    bne @validate
    cmp #$0d
    bne @bad
    ldx #0
@copy:
    lda sector_buffer,x
    sta exec_buffer,x
    inx
    cpx file_length
    bne @copy
    stx exec_count
    lda #0
    sta exec_pos
    clc
    rts
@bad:
    sec
    rts

dfs_load_basic:
    cld
    stx name_ptr
    sty name_ptr+1
    ldy #0
    jsr find_file
    bcs @end
    lda #0
    sta destination
    lda #$19
    sta destination+1
    jsr load_user
    bcs @end
    ldx end_address
    ldy end_address+1
@end:
    rts

dfs_osfind:
    cld
    cmp #0
    bne @open
    cpy #0
    beq @close
    cpy #1
    bne @absent
@close:
    lda #0
    sta channel_open
    rts
@open:
    cmp #$40
    bne @absent
    lda channel_open
    bne @absent
    stx name_ptr
    sty name_ptr+1
    txa
    pha
    tya
    pha
    ldy #0
    jsr open_channel
    jmp restore_xy
@absent:
    lda #0
    rts

open_channel:
    jsr find_file
    bcs @fail
    lda lba
    sta channel_lba
    lda lba+1
    sta channel_lba+1
    lda file_length
    sta channel_left
    lda file_length+1
    sta channel_left+1
    lda #0
    sta channel_pos
    lda #1
    sta channel_open
    clc
    rts
@fail:
    lda #0
    rts

dfs_osbget:
    cld
    cpy #1
    bne @eof
    lda channel_open
    beq @eof
    lda channel_left
    ora channel_left+1
    beq @eof
    txa
    pha
    tya
    pha
    jsr read_channel_byte
    jmp restore_xy
@eof:
    lda #$fe
    sec
    rts

read_channel_byte:
    lda channel_lba
    sta lba
    lda channel_lba+1
    sta lba+1
    jsr read_sector
    bcs @bad
    ldx channel_pos
    lda sector_buffer,x
    inc channel_pos
    bne @count
    inc channel_lba
    bne @count
    inc channel_lba+1
@count:
    ldx channel_left
    bne @low
    dec channel_left+1
@low:
    dec channel_left
    clc
    rts
@bad:
    lda #$c7
    rts

dfs_osfile:
    cld
    cmp #0
    beq @supported
    cmp #$ff
    beq @supported
    cmp #5
    beq @supported
    lda #0
    sec
    rts
@supported:
    sta block_op
    stx block
    sty block+1
    txa
    pha
    tya
    pha
    jsr file_operation
    jmp restore_xy

file_operation:
    lda block+1
    cmp #$08
    bcc @invalid
    cmp #$7f
    bcc @name
    bne @invalid
    lda block
    cmp #$ef
    bcc @name
@invalid:
    jmp @fail
@name:
    ldy #0
    lda (block),y
    sta name_ptr
    iny
    lda (block),y
    sta name_ptr+1
    ldy #0
    lda block_op
    bne @lookup
    jmp save_file
@lookup:
    jsr find_file
    bcc :+
    jmp @fail
:
    lda block_op
    cmp #5
    beq @report
    ldy #6
    lda (block),y
    bne @catalogue
    ldy #4
    lda (block),y
    tax
    iny
    cmp (block),y
    bne @fail
    txa
    beq @local_address
    cmp #$ff
    bne @fail
@local_address:
    ldy #2
    lda (block),y
    sta destination
    iny
    lda (block),y
    sta destination+1
    jmp @load
@catalogue:
    jsr catalogue_destination
@load:
    jsr validate_destination
    bcs @fail
    ; The control block and payload must not overlap.
    lda block
    cmp end_address
    lda block+1
    sbc end_address+1
    bcs @copy
    clc
    lda block
    adc #17
    tax
    lda block+1
    adc #0
    tay
    txa
    cmp destination
    tya
    sbc destination+1
    bcs @fail
@copy:
    jsr copy_file
    bcs @fail
@report:
    ldx #0
    ldy #2
@fields:
    lda load_addr,x
    sta (block),y
    iny
    inx
    lda load_addr,x
    sta (block),y
    iny
    inx
    lda #0
    sta (block),y
    iny
    sta (block),y
    iny
    cpx #4
    bne @fields
    lda file_length
    sta (block),y
    iny
    lda file_length+1
    sta (block),y
    ldy #12
    lda #0
@clear:
    sta (block),y
    iny
    cpy #18
    bne @clear
    bit file_flags
    bpl @unlocked
    ldy #14
    lda #$0a
    sta (block),y
@unlocked:
    lda #1
    clc
    rts
@fail:
    lda #0
    sec
    rts

; Services that push input X then Y share this return path without moving C.
restore_xy:
    sta block_op
    pla
    tay
    pla
    tax
    lda block_op
    rts

dfs_oscli:
    cld
    stx name_ptr
    sty name_ptr+1
    txa
    pha
    tya
    pha
    jsr execute_command
    jmp restore_xy

execute_command:
    ldy #0
    jsr skip_spaces
    bcs @unknown
    cmp #'*'
    bne @first
    iny
    jsr skip_spaces
    bcs @unknown
@first:
    sty name_offset
    ldx #0
@candidate:
    stx command_idx
    ldy name_offset
@word:
    cpy #$80
    bcs @unknown
    lda cli_words,x
    beq @separator
    lda (name_ptr),y
    jsr upper_case
    cmp cli_words,x
    bne @next
    inx
    iny
    bne @word
@separator:
    lda (name_ptr),y
    cmp #' '
    beq @dispatch
    cmp #$0d
    beq @dispatch
@next:
    lda command_idx
    clc
    adc #5
    tax
    cpx #20
    bcc @candidate
@unknown:
    ldx #<command_error
    ldy #>command_error
    jmp print_error
@dispatch:
    lda command_idx
    beq cli_catalogue
    cmp #5
    beq @exec
    jsr find_file
    bcs @file_error
    jsr catalogue_destination
    lda command_idx
    cmp #10
    bne @load
    jsr validate_run
    bcs @file_error
    jsr load_user
    bcs @file_error
    jsr call_exec_addr
    clc
    rts
@load:
    jsr load_user
    bcs @file_error
    rts
@exec:
    jsr find_file
    bcs @file_error
    jsr queue_exec
    bcc @complete
@file_error:
    jmp print_file_error
@complete:
    rts

catalogue_destination:
    lda load_addr
    sta destination
    lda load_addr+1
    sta destination+1
    rts

validate_run:
    sec
    lda exec_addr
    sbc load_addr
    tax
    lda exec_addr+1
    sbc load_addr+1
    bcc @bad
    cmp file_length+1
    bcc @ok
    bne @bad
    cpx file_length
    bcs @bad
@ok:
    clc
    rts
@bad:
    sec
    rts

call_exec_addr:
    jmp (exec_addr)

cli_catalogue:
    jsr skip_spaces
    bcc :+
    jmp print_file_error
:
    cmp #'0'
    bne @end
    iny
    jsr skip_spaces
    bcc @end
    jmp print_file_error
@end:
    cmp #$0d
    beq :+
    jmp print_file_error
:
    jsr read_catalogue
    bcc :+
    jmp print_file_error
:
    ldx #0
@title_one:
    lda catalogue,x
    jsr print_cat_byte
    inx
    cpx #8
    bne @title_one
    ldx #0
@title_two:
    lda metadata,x
    jsr print_cat_byte
    inx
    cpx #4
    bne @title_two
    jsr osnewl
    lda #0
    sta entry
@file:
    lda entry
    cmp entry_limit
    beq @ok
    clc
    adc #8
    sta entry
    tax
    ldy #7
@char:
    lda catalogue,x
    and #$7f
    jsr print_cat_byte
    inx
    dey
    bne @char
    jsr osnewl
    jmp @file
@ok:
    clc
    rts

print_cat_byte:
    cmp #' '
    bcc @stop
    cmp #$7f
    bcs @stop
    jmp oswrch
@stop:
    rts

print_file_error:
    ldx #<file_error
    ldy #>file_error
print_error:
    stx name_ptr
    sty name_ptr+1
    ldy #0
@next:
    lda (name_ptr),y
    beq @finish
    jsr oswrch
    iny
    bne @next
@finish:
    jsr osnewl
    sec
    rts

cli_words:
    .byte "CAT",0,0,"EXEC",0,"RUN",0,0,"LOAD",0
boot_name:
    .byte "!BOOT",13
file_error:
    .asciiz "File not found or disc unreadable"
command_error:
    .asciiz "Unsupported disc command"

.include "dfs-save.inc"
