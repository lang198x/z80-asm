        org $8000
        RES 4,(IY+$00)
        OR IXL
        RES 4,C
        LD IYH,D
        LD B,(IY+$45)
        SRA B
