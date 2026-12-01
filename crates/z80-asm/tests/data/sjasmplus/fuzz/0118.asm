        org $8000
        RR (IY-$07)
        RES 3,(IX+$32)
        LD E,(IX-$49)
        RES 6,A
        ADD A,$A3
        OR C
