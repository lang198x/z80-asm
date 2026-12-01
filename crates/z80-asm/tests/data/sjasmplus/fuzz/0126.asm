        org $8000
        LD IXL,C
        SRL A
        SRL B
        RST $38
        BIT 1,(IY+$24)
        DEC IX
