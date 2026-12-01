        org $8000
        SET 1,D
        BIT 1,(IY-$7C)
        ADC A,C
        LD A,(IY-$39)
        BIT 5,C
        RES 5,H
