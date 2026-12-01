        org $8000
        LD E,(HL)
        SET 7,C
        RR D
        AND L
        LD IYL,D
        LD L,A
