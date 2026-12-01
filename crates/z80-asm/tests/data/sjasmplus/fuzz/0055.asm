        org $8000
        IN E,(C)
        OR L
        RES 7,D
        LD D,(IX-$14)
        BIT 1,C
        OUT (C),B
