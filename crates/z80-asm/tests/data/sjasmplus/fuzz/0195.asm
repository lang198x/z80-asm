        org $8000
        JP P,$A23C
        CP C
        SET 7,A
        LD IY,($9317)
        SET 5,B
        BIT 3,D
