        org $8000
        ADC A,L
        LD R,A
        RES 0,A
        LD IXL,D
        LD D,A
        SET 6,H
