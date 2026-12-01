        org $8000
        JP NC,$8ACD
        RRA
        AND (HL)
        XOR E
        DEC IXH
        RES 7,A
