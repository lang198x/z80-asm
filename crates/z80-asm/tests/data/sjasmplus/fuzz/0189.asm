        org $8000
        BIT 0,A
        RES 5,C
        OUTI
        RES 0,E
        SET 6,A
        LD L,(IY+$14)
