        org $8000
        RLC H
        OR L
        LD L,C
        LD L,L
        RES 2,H
        SLA (IX-$79)
