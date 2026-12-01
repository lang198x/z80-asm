        org $8000
        RES 7,H
        RLC (HL)
        LD E,IXH
        BIT 3,E
        SET 7,C
        BIT 5,B
