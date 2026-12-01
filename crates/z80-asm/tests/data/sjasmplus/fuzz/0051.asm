        org $8000
        BIT 3,(IY-$2B)
        ADC A,IXL
        RES 0,C
        LD A,IYL
        RES 7,(IX+$3B)
        SET 4,(IX+$67)
