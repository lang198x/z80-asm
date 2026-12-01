        org $8000
        LD H,A
        RES 0,E
        DI
        OR B
        ADC A,(IX+$67)
        LD ($7341),HL
