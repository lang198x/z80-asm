        org $8000
        BIT 3,(HL)
        BIT 6,D
        LD A,C
        LD IXL,E
        LD C,IYH
        BIT 3,(IX+$46)
