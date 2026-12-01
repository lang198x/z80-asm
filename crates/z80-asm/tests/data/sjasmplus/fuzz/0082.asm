        org $8000
        DEC (HL)
        LD B,IYH
        SRA E
        ADC A,$25
        RES 4,A
        INC A
