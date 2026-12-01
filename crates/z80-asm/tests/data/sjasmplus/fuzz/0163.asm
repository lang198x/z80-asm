        org $8000
        RES 1,(IY+$3C)
        SET 7,D
        DEC (IX-$0B)
        PUSH IX
        RES 1,D
        LD H,C
