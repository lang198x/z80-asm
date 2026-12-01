        org $8000
        SET 6,(IX-$2D)
        RES 0,D
        BIT 5,D
        ADC A,$E0
        RES 6,H
        RES 6,E
