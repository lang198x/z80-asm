        org $8000
        LD B,D
        SBC HL,DE
        LD B,L
        OR IXH
        LD A,H
        LD A,(DE)
