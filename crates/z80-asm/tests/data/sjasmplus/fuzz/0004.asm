        org $8000
        LD C,(IY+$0C)
        LD R,A
        LD H,H
        CPI
        RES 3,H
        BIT 2,(IX-$43)
