        org $8000
        CALL PE,$0C4D
        ADC A,L
        SUB IXL
        RES 7,H
        OUT ($4B),A
        RES 4,C
