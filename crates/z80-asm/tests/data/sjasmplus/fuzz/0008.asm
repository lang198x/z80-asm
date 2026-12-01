        org $8000
        RES 5,(IY-$5E)
        LD (IX-$63),E
        LD ($4E91),DE
        EXX
        BIT 4,B
        RES 2,B
