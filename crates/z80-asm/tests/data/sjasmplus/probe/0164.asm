 ld a,[ix+5]
 jp [hl]
 ld [1234h],a
 ld a,[1234h]
 ld hl,[1234h]
 ld [1234h],hl
 ex [sp],hl
