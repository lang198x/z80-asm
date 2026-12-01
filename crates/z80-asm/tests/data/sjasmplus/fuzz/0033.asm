        org $8000
        BIT 6,D
        RES 3,E
        RES 3,E
        RLC (HL)
        BIT 7,H
        SBC A,IXL
