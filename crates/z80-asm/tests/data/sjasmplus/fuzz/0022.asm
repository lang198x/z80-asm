        org $8000
        SET 7,(HL)
        LD IXL,A
        BIT 3,(IX+$0B)
        BIT 6,H
        RES 4,B
        DEC L
