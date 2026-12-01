        org $8000
        SET 7,(HL)
        CP E
        BIT 5,(HL)
        LD IYH,E
        LD L,C
        RR L
