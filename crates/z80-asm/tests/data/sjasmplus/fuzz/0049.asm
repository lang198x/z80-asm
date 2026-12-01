        org $8000
        RRC A
        LD IX,$D009
        SLA (HL)
        BIT 7,H
        SBC HL,HL
        ADC A,IYL
