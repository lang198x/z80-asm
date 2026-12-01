        org $8000
        LD A,L
        ADD HL,BC
        ADD A,L
        LD IXL,A
        SBC HL,BC
        JP NC,$9614
