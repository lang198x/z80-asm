        org $8000
        LD C,D
        SET 7,C
        RST $18
        SET 3,(IX+$01)
        LD B,L
        LD H,$3B
