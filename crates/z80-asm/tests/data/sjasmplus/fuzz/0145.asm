        org $8000
        BIT 1,C
        BIT 4,(IX-$1B)
        BIT 3,(IX-$0E)
        RES 7,(IX+$64)
        ADD HL,$1063
        BIT 1,D
