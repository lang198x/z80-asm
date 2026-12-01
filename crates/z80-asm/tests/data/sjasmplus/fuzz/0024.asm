        org $8000
        LD (IX-$3F),A
        LD SP,IY
        JP Z,$B678
        LD (HL),D
        LD A,(IX-$05)
        LD HL,$4C02
