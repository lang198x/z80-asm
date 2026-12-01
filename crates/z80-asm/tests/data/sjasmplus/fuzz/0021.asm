        org $8000
        BIT 2,(HL)
        BIT 4,H
        SUB IYH
        INC (IX-$34)
        BIT 5,B
        LD IXL,IXL
