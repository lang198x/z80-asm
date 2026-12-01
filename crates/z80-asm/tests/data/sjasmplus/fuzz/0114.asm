        org $8000
        EX (SP),IX
        SET 7,(IX-$33)
        IN B,(C)
        INC C
        SET 1,D
        JP Z,$978C
