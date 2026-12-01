        org $8000
        OUT ($DD),A
        CALL NZ,$2A18
        INC D
        BSRL DE,B
        BIT 2,(IY-$5C)
        SET 6,C
