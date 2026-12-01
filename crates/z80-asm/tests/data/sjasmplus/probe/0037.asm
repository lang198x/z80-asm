 STRUCT Hitbox
x0 BYTE 0
x1 BYTE 0
y0 BYTE 1
y1 BYTE 0
 ENDS
a Hitbox { $02, $0e, $00, $07 }
b Hitbox
c Hitbox { $11, $22 }
d Hitbox { , $33 }
e Hitbox { }
f Hitbox { $11, }
 Hitbox { $00, $02, $00, $06 }
 ld a,(c.x1)
