        org $8000
        CCF
        RES 3,H
        LD H,(IY-$73)
        PUSH DE
        SLA (IX-$42)
        SWAPNIB
