        org $8000
        LD A,R
        SUB E
        JP C,$CDC1
        SET 6,H
        LD B,E
        SET 7,D
