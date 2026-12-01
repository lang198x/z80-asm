        org $8000
        LD E,IYH
        JR C,$7FE3
        SUB (IY-$07)
        RES 1,H
        SET 2,A
        SET 0,L
