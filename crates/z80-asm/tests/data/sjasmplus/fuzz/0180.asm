        org $8000
        LD IXL,IXH
        BIT 3,A
        RL A
        ADD A,IYH
        LD A,IYL
        LD IXH,$71
