        org $8000
        LD IXL,$C4
        LD (IY+$65),E
        EX DE,HL
        RES 7,A
        LD H,A
        RET C
