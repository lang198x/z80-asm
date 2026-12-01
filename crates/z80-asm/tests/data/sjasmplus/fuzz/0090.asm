        org $8000
        BIT 6,(IY+$68)
        LD (HL),C
        RES 6,L
        OR (IX-$4D)
        BIT 0,C
        LD IXL,A
