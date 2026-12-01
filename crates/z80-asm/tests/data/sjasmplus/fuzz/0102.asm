        org $8000
        RST $00
        LD E,B
        BIT 0,B
        LD IXL,B
        XOR IXL
        SUB IXL
