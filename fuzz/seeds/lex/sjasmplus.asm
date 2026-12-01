 DEFINE X 2
 DEFARRAY arr 1, 2, 3
start ld a,X : nop // c
 /* a
 b */ db arr[1]
 IF X
 .2 nop
 ELSEIF 1
 halt
 ENDIF
m MACRO a, b
 db a, b
 DUP 2, i
 db i
 EDUP
 ENDM
 m 1, <2,3>
 m b=1, a=2
 .2 IF 1
 nop
 ENDIF
 ld a,1
 ENDIF
 WHILE 0, 3
 nop
 ENDW
 INCLUDE "inc.asm"
 m1 5
 LUA
 x = 1
 ENDLUA
 IFUSED start
 nop
 ENDIF
 END
 nop
