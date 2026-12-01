        org $8000
        ADD HL,HL
        LD A,$0D
        BIT 6,B
        LD IX,$8599
        AND H
        SLA B
