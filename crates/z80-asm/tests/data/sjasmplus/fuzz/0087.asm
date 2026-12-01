        org $8000
        SRL (HL)
        ADD A,H
        LD IXL,D
        LD D,L
        LD IYH,$BA
        SET 4,C
