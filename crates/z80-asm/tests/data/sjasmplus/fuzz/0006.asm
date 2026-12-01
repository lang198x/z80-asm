        org $8000
        BIT 3,E
        OR H
        BIT 2,C
        SET 4,(IX+$44)
        LD IXH,$D4
        PUSH IX
