        org $8000
        SBC A,IYL
        AND L
        JP NC,$95FF
        BIT 0,C
        RES 7,C
        LD IYH,B
