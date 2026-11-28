; SPDX-License-Identifier: Apache-2.0
; Finite fixed-amplitude tones using the public OSWORD 7 parameter block.
; BBC User Guide SOUND and ch. 45, Acorn Advanced User Guide §§23.2–23.5.

SOUND_QUEUE_LENGTH = 4
SOUND_WAIT_PAGES = 12 ; 3,072 polling iterations, more than one 50 ms tone unit.
sound_active        = $0270 ; Remaining twentieths of a second per voice.
sound_ticks         = $0273 ; Remaining centiseconds in the current twentieth.
sound_count         = $0276 ; Pending notes per voice.
sound_head          = $0279 ; Oldest pending slot per voice.
sound_flags         = $027c
sound_units         = $027d
sound_note          = $027e
sound_level         = $027f
sound_high          = $0280
sound_ddra          = $0281
sound_request_level = $0282
sound_request_flags = $0283
sound_queue_units   = $0284 ; Four slots per voice, twelve per field.
sound_queue_pitch   = $0290
sound_queue_volume  = $029c
sound_wait_lo       = $02a8
sound_wait_hi       = $02a9
sound_wait_units    = $02aa

mos_sound_request:
    ; Validate the whole block before changing any queue or touching hardware.
    ldy #1
    lda (word_block),y
    bne @invalid
    dey
    lda (word_block),y
    sta sound_flags
    and #$ec ; Channel bits 0–1 and flush bit 4 are the supported subset.
    bne @invalid
    lda sound_flags
    and #3
    beq @invalid ; Noise and envelope playback are outside this profile.
    tax
    dex
    ldy #3
    lda (word_block),y
    beq @silent_level
    cmp #$ff
    bne @invalid
    dey
    lda (word_block),y
    cmp #$f1
    bcc @invalid
    clc
    adc #15
    sta sound_request_level
    jmp @pitch
@silent_level:
    dey
    lda (word_block),y
    bne @invalid
    lda #15
    sta sound_request_level
@pitch:
    ldy #5
    lda (word_block),y
    bne @invalid
    dey
    lda (word_block),y
    sta sound_note
    ldy #7
    lda (word_block),y
    bne @invalid
    dey
    lda (word_block),y
    cmp #255
    beq @invalid
    sta sound_units
    jmp @submit
@invalid:
    jmp mos_bad_parameter
@submit:
    php
    pla
    pha
    sei
    sta sound_request_flags
    lda sound_flags
    and #$10
    beq @queue
    lda #0
    sta sound_count,x
    sta sound_head,x
    sta sound_active,x
    lda sound_units
    beq :+
    jmp @start
:
    jsr mos_silence_voice
    jmp @accepted
@queue:
    lda sound_units
    bne :+
    jmp @accepted ; Zero duration queues no tone.
:
    lda sound_active,x
    beq @start
    lda sound_count,x
    cmp #SOUND_QUEUE_LENGTH
    bcc @enqueue
    ; The steady clock interrupt retires an expired note. An unavailable or
    ; one-shot T1 source cannot make sustained progress on a full queue.
    lda sound_request_flags
    and #$04
    bne @busy
    lda SYS_IER
    and SYS_ACR
    and #$40
    beq @busy
    lda sound_active,x
@progress:
    sta sound_wait_units
    lda #0
    sta sound_wait_lo
    lda #SOUND_WAIT_PAGES
    sta sound_wait_hi
@wait:
    cli
    jsr mos_poll_escape
    sei
    bit ESCAPE
    bmi @cancel
    lda sound_count,x
    cmp #SOUND_QUEUE_LENGTH
    bcc @enqueue
    ; The VIA mode bits alone cannot prove that the IRQ runs the MOS clock.
    ; Refresh only if the active note's remaining duration has decreased.
    lda sound_active,x
    cmp sound_wait_units
    bcc @progress
    dec sound_wait_lo
    bne @wait
    dec sound_wait_hi
    bne @wait
    jmp @busy
@cancel:
    jsr mos_silence
    jmp @accepted
@enqueue:
    clc
    adc sound_head,x
    and #SOUND_QUEUE_LENGTH-1
    ora mos_sound_voice_slot,x
    tay
    lda sound_units
    sta sound_queue_units,y
    lda sound_note
    sta sound_queue_pitch,y
    lda sound_request_level
    sta sound_queue_volume,y
    inc sound_count,x
    jmp @accepted
@start:
    lda sound_request_level
    sta sound_level
    lda sound_units
    ldy sound_note
    jsr mos_start_voice
@accepted:
    plp
    clc
    rts
@busy:
    plp
    jmp mos_bad_parameter

; X is voice index, Y is pitch, A is duration; sound_level is attenuation.
mos_start_voice:
    sta sound_active,x
    lda #5
    sta sound_ticks,x
    lda mos_period_low,y
    and #15
    ora mos_tone_register,x
    jsr mos_psg_write
    lda mos_period_low,y
    lsr a
    lsr a
    lsr a
    lsr a
    sta sound_high
    lda mos_period_high,y
    asl a
    asl a
    asl a
    asl a
    ora sound_high
    jsr mos_psg_write
    lda sound_level
    ora #$10
    ora mos_tone_register,x
    jmp mos_psg_write

mos_sound_tick:
    ; The outer clock IRQ preserves A. Preserve interrupted X and Y as well.
    txa
    pha
    tya
    pha
    ldx #2
@voice:
    lda sound_active,x
    beq @next
    dec sound_ticks,x
    bne @next
    dec sound_active,x
    beq @finished
    lda #5
    sta sound_ticks,x
    bne @next
@finished:
    lda sound_count,x
    beq @mute
    dec sound_count,x
    lda sound_head,x
    ora mos_sound_voice_slot,x
    tay
    lda sound_head,x
    clc
    adc #1
    and #SOUND_QUEUE_LENGTH-1
    sta sound_head,x
    lda sound_queue_volume,y
    sta sound_level
    lda sound_queue_units,y
    pha
    lda sound_queue_pitch,y
    tay
    pla
    jsr mos_start_voice
    jmp @next
@mute:
    jsr mos_silence_voice
@next:
    dex
    bpl @voice
    pla
    tay
    pla
    tax
    rts

mos_silence:
    php
    sei
    ldx #2
@loop:
    lda #0
    sta sound_active,x
    sta sound_count,x
    sta sound_head,x
    jsr mos_silence_voice
    dex
    bpl @loop
    lda #$ff
    jsr mos_psg_write
    plp
    rts
mos_silence_voice:
    lda #$1f
    ora mos_tone_register,x
    jmp mos_psg_write

; A is a PSG byte. Call while IRQs are masked. Temporarily release the
; keyboard selector before driving PA7, then restore its normal MOS state.
mos_psg_write:
    pha
    lda SYS_DDRA
    sta sound_ddra
    lda #8
    sta SYS_PB ; End a prior write even if the caller left Q0 selected.
    lda #$0b
    sta SYS_PB ; Set IC32 Q3 high.
    lda #$ff
    sta SYS_DDRA
    pla
    sta SYS_PA
    lda #0
    sta SYS_PB ; IC32 Q0 low, sound write enable.
.repeat 8
    nop
.endrepeat
    lda #8
    sta SYS_PB ; Allow at least eight microseconds before release.
    lda sound_ddra
    sta SYS_DDRA
    lda #3
    sta SYS_PB ; Re-enable directed keyboard reads.
    rts

; BASIC channel 1 is the third TI tone generator (Acorn register order).
mos_tone_register:
    .byte $c0, $a0, $80
mos_sound_voice_slot:
    .byte 0, SOUND_QUEUE_LENGTH, SOUND_QUEUE_LENGTH*2
mos_period_low:
    .incbin "tone-periods.bin", 0, 256
mos_period_high:
    .incbin "tone-periods.bin", 256, 256
