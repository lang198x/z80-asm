        org $8000
        SET 6,C
        BIT 4,E
        IN A,($BA)
        LD SP,IY
        RES 6,H
        OUT (C),L
