        org $8000
        RL H
        LD H,A
        RST $08
        BIT 4,A
        BIT 6,B
        LD D,IYL
