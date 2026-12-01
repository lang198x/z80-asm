        org $8000
        LD B,L
        BIT 3,(IX-$0A)
        SRL (HL)
        RES 2,A
        CPL
        SUB IXL
