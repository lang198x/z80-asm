        org $8000
        RES 4,E
        RRC (IY+$0E)
        ADC A,(HL)
        LD IXL,B
        XOR B
        SET 6,D
