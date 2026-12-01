        org $8000
        RES 6,D
        ADC A,B
        LD A,IYL
        SUB A
        RL L
        OUT (C),B
