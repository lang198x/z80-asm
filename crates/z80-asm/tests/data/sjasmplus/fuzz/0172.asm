        org $8000
        DEC IYL
        SBC A,E
        CP A
        BIT 3,(IY+$10)
        RES 7,L
        RES 2,E
