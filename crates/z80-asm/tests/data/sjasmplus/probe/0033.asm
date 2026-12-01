 STRUCT Hitbox
x0 BYTE 0
x1 BYTE 0
y0 BYTE 1
y1 BYTE 0
 ENDS
a Hitbox { $11, $22, ; x0, x1
 $33, $44 } ; y0, y1
 Hitbox {
 $55, ; one

 ; comment
 $66,
 $77
}
b Hitbox { $11
 $22 $33,
 $44 }
c Hitbox { $11
 , $22 }
d Hitbox { $11,
$22, $33, $44 }
 nop
