        org $8000
        CALL NC,$708D
        RLD
        LD L,B
        LD C,(HL)
        RES 2,E
        CP D
