        org $8000
        BIT 4,B
        INC SP
        BIT 0,E
        ADD IY,SP
        RES 0,(IX-$71)
        SET 2,(IY+$0B)
