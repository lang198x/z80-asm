A1 equ 1
B1 equ 0
 IF (A1 = 1) && (B1 = 0)
 ld a,1
 ENDIF
 IF !(A1 && B1)
 ld a,2
 ENDIF
