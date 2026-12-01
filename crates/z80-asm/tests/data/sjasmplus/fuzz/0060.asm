        org $8000
        SUB (HL)
        SET 0,(IY+$14)
        LD (HL),$DE
        BIT 3,B
        SRA E
        LD C,H
