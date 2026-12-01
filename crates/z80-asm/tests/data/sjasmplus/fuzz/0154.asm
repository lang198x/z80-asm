        org $8000
        JR C,$7F87
        RLC L
        CP IYL
        BIT 3,B
        EI
        BIT 4,A
