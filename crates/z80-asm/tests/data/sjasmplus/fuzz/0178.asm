        org $8000
        ADD HL,SP
        LD C,IYL
        SRL E
        CP A
        LD BC,$4756
        SLA (IX+$25)
