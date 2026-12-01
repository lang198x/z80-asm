        org $8000
        RES 6,B
        BIT 0,C
        LD BC,($0D3F)
        RES 2,(HL)
        ADC HL,BC
        RES 1,C
