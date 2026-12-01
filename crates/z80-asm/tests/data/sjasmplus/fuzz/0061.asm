        org $8000
        RES 0,B
        BIT 6,(IX+$2A)
        ADD IX,BC
        SET 1,L
        ADD A,$A4
        RES 7,C
