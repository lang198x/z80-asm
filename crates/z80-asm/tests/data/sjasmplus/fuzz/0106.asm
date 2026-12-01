        org $8000
        SET 5,A
        LD IYL,IYL
        SRA (HL)
        LD L,(IX-$2C)
        OR H
        JR C,$803D
