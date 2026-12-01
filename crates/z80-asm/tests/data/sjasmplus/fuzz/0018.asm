        org $8000
        SLA E
        LD H,E
        AND L
        RES 1,(IY+$32)
        RES 0,D
        INC SP
