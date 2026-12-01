        org $8000
        BIT 5,A
        RES 5,A
        LD C,IXH
        BIT 1,L
        CPDR
        ADD HL,HL
