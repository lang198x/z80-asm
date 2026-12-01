        org $8000
        BIT 4,H
        LD IYL,B
        LD (IY-$76),L
        SET 4,(IY-$49)
        SLA (IY-$7E)
        ADD A,A
