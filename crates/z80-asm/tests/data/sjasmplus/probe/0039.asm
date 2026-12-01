 STRUCT Pt
x BYTE 5
w WORD $1234
 ENDS
 STRUCT Box
tl Pt
n BYTE 9
 ENDS
p1 Pt
b1 Box
 dw p1, p1.x, p1.w, b1.tl.w, b1.n
