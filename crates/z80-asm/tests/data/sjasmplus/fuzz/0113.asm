        org $8000
        LD A,B
        LDDX
        LD H,(HL)
        SET 5,A
        SET 6,A
        SET 6,(IY-$71)
