        org $8000
        INC (IX-$71)
        RES 7,C
        INC IX
        LD (IX-$38),C
        BIT 0,D
        SBC A,B
