 STRUCT H
x0 BYTE 0
y0 BYTE 0
 ENDS
 STRUCT B
n BYTE 0
hb H
 ENDS
 db B, B.n, B.hb, B.hb.x0, B.hb.y0
