        org $8000
        RRC H
        BIT 3,(IX-$5E)
        ADC A,IYH
        RES 3,(HL)
        BIT 4,(HL)
        LD (IY-$2A),A
