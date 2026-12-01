        org $8000
        ADD IY,SP
        OUT (C),C
        RES 1,A
        LD L,A
        ADD A,IYL
        RES 0,(HL)
