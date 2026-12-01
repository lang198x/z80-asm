V equ 5
 IF V = 5
 ld a,1
 ENDIF
 IF V == 5
 ld a,2
 ENDIF
 IF V > 3
 ld a,3
 ENDIF
 IF V != 4
 ld a,4
 ENDIF
 IF V && 0
 ld a,5
 ENDIF
 IF V || 0
 ld a,6
 ENDIF
 IF !V
 ld a,7
 ENDIF
