        org $8000
        RES 3,L
        LD D,IXH
        ADC A,(IY-$2D)
        SBC HL,DE
        OR IXH
        SLL B
