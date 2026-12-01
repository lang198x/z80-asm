        org $8000
        SET 5,C
        EX (SP),IY
        JR NC,$7FFE
        LD H,D
        SRL C
        SET 4,B
