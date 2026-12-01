        org $8000
        LD ($3353),DE
        SET 2,B
        LDDR
        RETN
        RES 3,(HL)
        RLC C
