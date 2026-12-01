        org $8000
        LD IXH,IXL
        BSRL DE,B
        OR H
        BIT 1,L
        SBC HL,DE
        LDWS
