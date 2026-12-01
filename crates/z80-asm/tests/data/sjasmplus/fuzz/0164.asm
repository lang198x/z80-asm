        org $8000
        LD IXL,B
        AND IYL
        SLA E
        RL L
        LD L,E
        BIT 6,(IX+$62)
