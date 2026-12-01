        org $8000
        SET 1,C
        LD (HL),D
        ADD IY,BC
        RST $08
        ADD A,D
        RES 5,A
