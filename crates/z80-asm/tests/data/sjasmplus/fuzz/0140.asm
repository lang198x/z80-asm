        org $8000
        SET 5,E
        LD A,(BC)
        CP (IY+$20)
        AND (IY+$1F)
        SET 3,(IX-$78)
        RES 1,L
