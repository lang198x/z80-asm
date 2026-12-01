        org $8000
        LD C,$B7
        LD (IX-$5C),E
        SRA (HL)
        LD L,B
        ADD A,C
        ADC A,$57
