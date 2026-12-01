        org $8000
        INC IXH
        LD E,IYL
        LD C,IXL
        LD IXL,$E1
        ADC A,C
        LDIR
