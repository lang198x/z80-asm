        org $8000
        RES 6,(IY+$38)
        INC SP
        LD (IX+$70),B
        BIT 2,B
        LD B,B
        BIT 0,H
