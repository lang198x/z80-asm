        org $8000
        XOR L
        ADD HL,HL
        SET 5,D
        RLC A
        RES 3,A
        JR Z,$8069
