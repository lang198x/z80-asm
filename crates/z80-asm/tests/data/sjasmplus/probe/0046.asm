 MODULE m
 STRUCT S
f BYTE 0
g WORD 0
 ENDS
 db S, S.g
 ENDMODULE
 db m.S, m.S.g
