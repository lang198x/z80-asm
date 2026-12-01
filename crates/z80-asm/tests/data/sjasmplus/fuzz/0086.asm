        org $8000
        LD SP,IY
        SET 0,H
        CP (IX+$5B)
        RES 3,L
        BIT 4,(HL)
        BIT 6,(HL)
