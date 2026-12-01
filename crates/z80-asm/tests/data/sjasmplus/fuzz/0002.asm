        org $8000
        BIT 2,C
        BIT 5,L
        LD C,D
        SUB (HL)
        ADD A,L
        LD ($4E1F),BC
