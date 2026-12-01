        org $8000
        OUT (C),C
        SBC A,C
        ADC A,D
        IN H,(C)
        IN E,(C)
        SUB D
