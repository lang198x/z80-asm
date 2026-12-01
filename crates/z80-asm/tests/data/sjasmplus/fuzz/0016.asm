        org $8000
        RL (HL)
        SUB C
        RR E
        LD (HL),L
        SET 5,H
        CALL NZ,$A07B
