        org $8000
        INC HL
        SET 4,D
        RL H
        RES 7,B
        SET 7,D
        SLA (HL)
