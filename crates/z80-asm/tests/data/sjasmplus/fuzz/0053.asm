        org $8000
        LD A,(DE)
        LD H,(HL)
        ADD IX,DE
        LD E,$1F
        AND (IX+$71)
        HALT
