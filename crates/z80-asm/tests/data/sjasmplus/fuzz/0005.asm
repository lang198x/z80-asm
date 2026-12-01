        org $8000
        BIT 2,(HL)
        ADD A,IYH
        JR NZ,$8018
        SET 3,(IX+$2D)
        OUT (C),A
        LD IYL,IYL
