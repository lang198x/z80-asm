 STRUCT Rec
a BYTE 1
pad DS 2
b BYTE 2
 ENDS
n equ 3
c Rec { n+1, later*2 }
later equ $12
