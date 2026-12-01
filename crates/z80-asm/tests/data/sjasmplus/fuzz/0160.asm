        org $8000
        AND (IX+$00)
        BIT 1,C
        SBC HL,HL
        SET 4,D
        RES 3,C
        SET 4,(HL)
