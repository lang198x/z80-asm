        org $8000
        BIT 6,E
        LD (IX+$14),D
        LD H,$C2
        LD A,IYL
        BIT 2,D
        DEC B
