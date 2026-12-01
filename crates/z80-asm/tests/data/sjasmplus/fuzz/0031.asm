        org $8000
        ADD A,C
        LD C,(IY+$21)
        LD C,IYH
        BIT 7,D
        INC SP
        CALL NZ,$930C
