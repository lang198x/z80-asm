        org $8000
        SRL L
        LD D,IXL
        RES 6,H
        INC (IX+$62)
        XOR IXL
        SET 5,(IY-$37)
