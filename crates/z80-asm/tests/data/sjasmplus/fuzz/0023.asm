        org $8000
        CALL C,$C9E5
        RES 6,B
        SLA (IX+$78)
        SRA A
        RES 4,A
        LD IXH,A
