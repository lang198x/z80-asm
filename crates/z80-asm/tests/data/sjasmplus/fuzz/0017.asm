        org $8000
        LD IYH,A
        RLA
        RES 2,(HL)
        SET 2,A
        BIT 1,B
        BIT 2,D
