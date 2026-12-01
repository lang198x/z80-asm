        org $8000
        CALL P,$D1CE
        RST $00
        RL L
        ADD BC,$477F
        OUT (C),B
        NOP
