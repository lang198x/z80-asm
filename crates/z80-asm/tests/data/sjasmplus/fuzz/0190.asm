        org $8000
        RES 1,D
        BIT 7,(HL)
        LD (HL),C
        LD C,(HL)
        RLC H
        RST $30
