        org $8000
        ADD HL,A
        BIT 7,(IY-$64)
        ADD DE,A
        BIT 1,H
        CALL NC,$AA3B
        RES 4,(IY-$63)
