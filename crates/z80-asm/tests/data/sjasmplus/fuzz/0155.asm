        org $8000
        LD D,$DB
        RES 6,C
        SBC A,IYH
        LD IY,($3079)
        AND E
        SLL D
