 MACRO mk
lbl: db 1
 ENDM
 MODULE foo
 mk
 ENDMODULE
 db foo.lbl
