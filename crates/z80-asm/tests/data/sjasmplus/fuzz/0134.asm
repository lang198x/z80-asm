        org $8000
        BIT 6,L
        SET 5,C
        LD B,H
        SLL A
        RRC C
        RL B
