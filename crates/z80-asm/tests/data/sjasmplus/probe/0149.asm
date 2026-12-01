 MACRO inner v
 ld a,v
 ENDM
 MACRO outer w
 inner w
 ENDM
 outer 5
