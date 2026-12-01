 STRUCT B
active BYTE
pAddr WORD
pSeq DW $0000
loop DB $00
pad DS 2
 ENDS
 db B, B.active, B.pAddr, B.pSeq, B.loop, B.pad
