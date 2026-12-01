        org $8000
        DEC (HL)
        SET 6,H
        SET 4,A
        SET 1,C
        RES 0,L
        LD IXH,E
