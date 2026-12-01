        org $8000
        BIT 2,(HL)
        BIT 3,L
        LD SP,HL
        LD L,L
        LD C,IYL
        SBC A,L
