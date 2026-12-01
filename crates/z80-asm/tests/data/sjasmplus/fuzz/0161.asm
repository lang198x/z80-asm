        org $8000
        LD IYH,E
        LD A,(HL)
        AND C
        MUL
        SET 1,(IX-$20)
        DAA
