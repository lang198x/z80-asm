        org $8000
        DEC (IY-$69)
        BIT 2,(HL)
        ADD A,(HL)
        BIT 3,D
        LD B,C
        LDIR
