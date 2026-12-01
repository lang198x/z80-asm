        org $8000
        ADC HL,SP
        RET P
        AND IYH
        LD A,(DE)
        SLA (IX+$1E)
        CP C
