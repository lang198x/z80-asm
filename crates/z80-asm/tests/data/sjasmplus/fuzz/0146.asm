        org $8000
        RL H
        AND (IY+$34)
        BIT 2,A
        RES 5,E
        INC C
        RST $28
