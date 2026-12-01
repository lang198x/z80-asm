        org $8000
        CP (IX+$3C)
        RES 6,A
        RES 2,B
        LD L,B
        SBC A,IYL
        JP M,$6FEB
