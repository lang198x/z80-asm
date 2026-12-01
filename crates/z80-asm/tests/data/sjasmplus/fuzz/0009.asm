        org $8000
        SET 7,(HL)
        LD IXL,IXH
        LD D,C
        LD D,(IY+$45)
        SLA A
        LD A,L
