        org $8000
        ADC A,(HL)
        RES 6,(HL)
        LD IXL,A
        SET 5,B
        SET 6,D
        RES 2,L
