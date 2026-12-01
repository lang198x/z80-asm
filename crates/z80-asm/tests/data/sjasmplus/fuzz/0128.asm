        org $8000
        CP L
        ADC A,IYL
        POP AF
        OUT (C),B
        RES 4,A
        RST $30
