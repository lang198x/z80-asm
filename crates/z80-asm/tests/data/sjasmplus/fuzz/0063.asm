        org $8000
        CP (IY+$14)
        SET 2,D
        SET 6,C
        OR IXH
        RES 2,A
        LD L,(IX-$4D)
