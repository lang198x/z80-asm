        org $8000
        LD C,(IY+$09)
        SRA B
        LD SP,$695B
        ADC HL,HL
        LD B,E
        ADC A,IYH
